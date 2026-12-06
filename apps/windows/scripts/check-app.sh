#!/usr/bin/env bash
# Type-check the WinUI app without Windows: validates the XAML that can be validated offline (well-formed, element
# types, properties, x:Bind paths, event handlers, resource keys) and compiles the app's C# against WinUI.
# It does not replace the Windows build (CI): markup values, converters and layout are only checked there.
#   scripts/check-app.sh
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
python3 "$here/scripts/xaml_check.py" "$here/JobTracker.App" "$here/JobTracker.App.Check/obj/xaml" "$here/Directory.Packages.props"
cd "$here/JobTracker.App.Check"
dotnet restore -v q --nologo >/dev/null
# Compile only: the later build steps (resource packing) need Windows tools.
dotnet msbuild -t:Compile -v:q -nologo -clp:NoSummary
echo "check-app: OK"
