#!/usr/bin/env bash
# Type-check the WinUI app without Windows: validates the XAML that can be validated offline (well-formed, element
# types, properties, x:Bind paths, event handlers, resource keys) and compiles the app's C# against WinUI.
# It does not replace the Windows build (CI): markup values, converters and layout are only checked there.
#   scripts/check-app.sh
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
python3 "$here/scripts/xaml_check.py" "$here/JobTracker.App" "$here/JobTracker.App.Check/obj/xaml" "$here/Directory.Packages.props"
# WinUI generates `new T()` for every type with a public parameterless constructor that XAML can reach (bound
# property types included); `required` members make that generated code fail to compile, on Windows only.
if grep -rnE '^[[:space:]]*public required ' "$here/JobTracker.ViewModels" "$here/JobTracker.App" --include='*.cs' \
    --exclude-dir=obj --exclude-dir=bin; then
  echo "check-app: error: no 'required' members in view-model or app types (see README, Conventions)" >&2
  exit 1
fi
cd "$here/JobTracker.App.Check"
dotnet restore -v q --nologo >/dev/null
# Compile only: the later build steps (resource packing) need Windows tools.
dotnet msbuild -t:Compile -v:q -nologo -clp:NoSummary
echo "check-app: OK"
