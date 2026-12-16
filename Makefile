# Build the macOS app in Release and install it in /Applications.
#
#   make install   build (Rust core + Tectonic + Xcode project + app), quit the running app, copy it to /Applications
#   make plugin    point Claude Code's jobtracker plugin at the installed app's bundled plugin folder
#   make dist      build and zip the app for sharing: dist/JobTracker-<version>-macos-<arch>.zip
#   make run       open the installed app
#
# The installed app is launched without JOBTRACKER_DATA_DIR, so it always uses
# ~/Library/Application Support/JobTracker. Keep /tmp data folders for throwaway development data only.

MACOS    := apps/macos
DERIVED  := $(MACOS)/DerivedData
BUILT    := $(DERIVED)/Build/Products/Release/JobTracker.app
DEST     := /Applications/JobTracker.app
PLUGIN   := $(DEST)/Contents/Resources/plugin
BUNDLE   := net.marcofilippozzi.jobtracker
VERSION  := $(shell sed -n 's/.*MARKETING_VERSION: *"\(.*\)"/\1/p' $(MACOS)/project.yml)
# CFBundleVersion. CI passes its run number, and a VERSION of its own: make dist VERSION=0.1.42 BUILD=42
BUILD    := 1
DIST     := dist
ZIP      := $(DIST)/JobTracker-$(VERSION)-macos-$(shell uname -m).zip
LSREG    := /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

.PHONY: help core tectonic project release install dist quit plugin run check-data

help:
	@sed -n '3,7p' Makefile | sed 's/^# *//'

core:
	$(MACOS)/scripts/build-core.sh --release

# The LaTeX engine bundled into the app (pinned version and checksum; a no-op once downloaded).
tectonic:
	$(MACOS)/scripts/fetch-tectonic.sh

project:
	cd $(MACOS) && xcodegen generate

# The Rust core is built for the host architecture only, so the app is too (Release defaults to universal).
release: core tectonic project
	xcodebuild -project $(MACOS)/JobTracker.xcodeproj -scheme JobTracker -configuration Release \
		-derivedDataPath $(DERIVED) -destination "platform=macOS,arch=$$(uname -m)" \
		ARCHS=$$(uname -m) ONLY_ACTIVE_ARCH=YES \
		MARKETING_VERSION=$(VERSION) CURRENT_PROJECT_VERSION=$(BUILD) -quiet build

# Quit any running JobTracker (Debug or installed) and wait for it to exit, so the database is closed cleanly.
quit:
	@if pgrep -x JobTracker >/dev/null; then \
		echo "Quitting JobTracker..."; \
		osascript -e 'quit app id "$(BUNDLE)"'; \
		for i in $$(seq 1 30); do pgrep -x JobTracker >/dev/null || exit 0; sleep 1; done; \
		echo "JobTracker did not quit within 30s; quit it manually and re-run." >&2; exit 1; \
	fi

install: release quit check-data
	rm -rf "$(DEST)"
	ditto "$(BUILT)" "$(DEST)"
	$(LSREG) -f "$(DEST)"
	@echo "Installed $(DEST). Run 'make plugin' once if Claude Code's plugin still points at a DerivedData build."

# The zip to hand to someone else. The app is ad-hoc signed, so the receiver has to allow it once (INSTALL.md).
# A build without the bundled LaTeX engine would compile no CV on a Mac without Tectonic: refuse to ship it.
dist: release
	@test -x "$(BUILT)/Contents/Helpers/tectonic" || { echo "Tectonic is not bundled in $(BUILT)" >&2; exit 1; }
	codesign --verify --deep --strict "$(BUILT)"
	rm -rf $(DIST) && mkdir -p $(DIST)
	ditto -c -k --sequesterRsrc --keepParent "$(BUILT)" "$(ZIP)"
	cp INSTALL.md $(DIST)/
	@shasum -a 256 "$(ZIP)"

# A saved JOBTRACKER_DATA_DIR user default would override the standard data folder; warn about it.
check-data:
	@dir=$$(defaults read $(BUNDLE) JOBTRACKER_DATA_DIR 2>/dev/null); \
	if [ -n "$$dir" ]; then \
		echo "warning: the app is set to use data folder '$$dir' (Settings or 'defaults')." >&2; \
		echo "         Remove it with: defaults delete $(BUNDLE) JOBTRACKER_DATA_DIR" >&2; \
	fi

# Removing the marketplace also drops the plugin's saved options (the server token): re-enter them afterwards with
# /plugin configure jobtracker@jobtracker. Only needed once, or when the plugin folder moves.
plugin:
	-claude plugin marketplace remove jobtracker
	claude plugin marketplace add "$(PLUGIN)"
	claude plugin install jobtracker@jobtracker

run:
	open "$(DEST)"
