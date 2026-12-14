#!/usr/bin/env python3
"""Offline checks for the WinUI app's XAML, and C# stand-ins for what the XAML compiler generates.

Usage: xaml_check.py <app dir> <output dir> <Directory.Packages.props>

For every .xaml file under the app directory this
  * fails on XML errors, on {StaticResource}/{ThemeResource} keys defined neither in the app nor in WinUI,
    on x:Bind in a DataTemplate without x:DataType, and on an x:Class without code-behind;
  * writes <output dir>/<name>.g.cs with: InitializeComponent, a field per x:Name, and one C# expression per
    element type, property/event attribute, attached property, event handler and x:Bind path, so that the C#
    compiler reports what does not exist (see JobTracker.App.Check).
The generated expressions are approximations of XAML's rules: when one is wrong for valid XAML, extend this
script rather than changing the XAML.
"""
import glob
import os
import re
import sys
import xml.etree.ElementTree as ET

PRESENTATION = "http://schemas.microsoft.com/winfx/2006/xaml/presentation"
XAML = "http://schemas.microsoft.com/winfx/2006/xaml"
IGNORED_NS_PARTS = ("expression/blend", "markup-compatibility")

USINGS = """
    using global::Microsoft.UI.Xaml;
    using global::Microsoft.UI.Xaml.Automation;
    using global::Microsoft.UI.Xaml.Controls;
    using global::Microsoft.UI.Xaml.Controls.Primitives;
    using global::Microsoft.UI.Xaml.Data;
    using global::Microsoft.UI.Xaml.Documents;
    using global::Microsoft.UI.Xaml.Input;
    using global::Microsoft.UI.Xaml.Media;
    using global::Microsoft.UI.Xaml.Media.Animation;
    using global::Microsoft.UI.Xaml.Media.Imaging;
    using global::Microsoft.UI.Xaml.Shapes;
    using global::Windows.UI;
    using Path = global::Microsoft.UI.Xaml.Shapes.Path;
    using Thickness = global::Microsoft.UI.Xaml.Thickness;
    using Application = global::Microsoft.UI.Xaml.Application;
    using Window = global::Microsoft.UI.Xaml.Window;
"""

# Keys the framework provides outside generic.xaml (system colours and accent ramp).
SYSTEM_KEY = re.compile(r"^(SystemColor\w+|SystemAccentColor\w*|SystemChrome\w+|SystemBase\w+|SystemAlt\w+|SystemList\w+)$")
BIND_OPTIONS = {"Mode", "Converter", "ConverterParameter", "ConverterLanguage", "FallbackValue", "TargetNullValue",
                "BindBack", "UpdateSourceTrigger"}
SKIPPED_ATTRIBUTES = {("Setter", "Target"), ("Setter", "Value"), ("Setter", "Property")}
errors = []


def error(path, message):
    errors.append(f"{path}: {message}")


def split_tag(tag):
    if tag.startswith("{"):
        uri, local = tag[1:].split("}", 1)
        return uri, local
    return "", tag


def parse(path):
    prefixes = {}
    root = None
    for event, item in ET.iterparse(path, events=("start-ns", "start")):
        if event == "start-ns":
            prefixes.setdefault(item[0], item[1])
        elif root is None:
            root = item
    return root, prefixes


def cs_type(uri, local):
    """C# name of an element type, or None when it is not a type to check (x:String, design-time, ...)."""
    if uri == PRESENTATION:
        return local
    if uri.startswith("using:"):
        return f"global::{uri[6:]}.{local}"
    return None


def cs_prefixed(name, prefixes, path):
    """'vm:Row' or 'Row' -> C# type name."""
    if ":" in name:
        prefix, local = name.split(":", 1)
        uri = prefixes.get(prefix, "")
        if not uri.startswith("using:"):
            if uri != PRESENTATION:
                error(path, f"unknown XML prefix '{prefix}' in '{name}'")
            return local
        return f"global::{uri[6:]}.{local}"
    return name


def split_top(text, sep=","):
    parts, depth, quote, current = [], 0, None, ""
    for ch in text:
        if quote:
            current += ch
            if ch == quote:
                quote = None
        elif ch in "'\"":
            quote = ch
            current += ch
        elif ch in "([{":
            depth += 1
            current += ch
        elif ch in ")]}":
            depth -= 1
            current += ch
        elif ch == sep and depth == 0:
            parts.append(current.strip())
            current = ""
        else:
            current += ch
    if current.strip():
        parts.append(current.strip())
    return parts


def bind_path(value):
    """The path of an {x:Bind ...} expression ('' when it binds to the context itself)."""
    inner = value.strip()[1:-1].strip()[len("x:Bind"):].strip()
    for part in split_top(inner):
        match = re.match(r"^(\w+)\s*=", part)
        if match and match.group(1) in BIND_OPTIONS:
            continue
        if match and match.group(1) == "Path":
            return part.split("=", 1)[1].strip()
        return part
    return ""


def cs_path(path, context, prefixes, xaml_path):
    """An x:Bind path (not a function call) as a C# member access, or None when it cannot be expressed."""
    if not path or "[" in path or "(" in path:
        return None
    if ":" in path:
        prefix, rest = path.split(":", 1)
        uri = prefixes.get(prefix, "")
        if not uri.startswith("using:"):
            error(xaml_path, f"unknown XML prefix '{prefix}' in x:Bind path '{path}'")
            return None
        return f"global::{uri[6:]}.{rest}"
    return f"{context}{path}"


def cs_argument(arg, context, prefixes, xaml_path):
    arg = arg.strip()
    if arg in ("x:True", "x:False"):
        return arg[2:].lower()
    if arg == "x:Null":
        return "null"
    if re.match(r"^-?\d+(\.\d+)?$", arg):
        return arg
    if len(arg) >= 2 and arg[0] in "'\"" and arg[-1] == arg[0]:
        return '"' + arg[1:-1].replace("\\", "\\\\").replace('"', '\\"') + '"'
    return bind_expression(arg, context, prefixes, xaml_path, as_value=True)


def bind_expression(path, context, prefixes, xaml_path, as_value=False):
    """C# for one x:Bind path: a call for function bindings, otherwise nameof(...) (a value when nested in a call)."""
    call = re.match(r"^([\w:.]+)\((.*)\)$", path, re.S)
    if call:
        callee = cs_path(call.group(1), context, prefixes, xaml_path)
        if callee is None:
            return None
        args = [cs_argument(a, context, prefixes, xaml_path) for a in split_top(call.group(2))]
        if any(a is None for a in args):
            return None
        return f"{callee}({', '.join(args)})"
    member = cs_path(path, context, prefixes, xaml_path)
    if member is None:
        return None
    return member if as_value else f"nameof({member})"


class File:
    def __init__(self, path, rel):
        self.path, self.rel = path, rel
        self.fields, self.instance, self.static, self.templates = [], [], [], []
        self.keys, self.used_keys = set(), []


def walk(f, element, prefixes, parent_type, in_template, data_type, style_target):
    uri, local = split_tag(element.tag)
    if any(part in uri for part in IGNORED_NS_PARTS):
        return
    element_type = None
    if "." in local:
        owner, prop = local.split(".", 1)
        owner_type = cs_type(uri, owner)
        if owner_type:
            if owner_type == parent_type:
                f.static.append(f"_ = nameof({owner_type}.{prop});")
            else:
                f.static.append(f"_ = nameof({owner_type}.Get{prop});")
        element_type = parent_type
    else:
        element_type = cs_type(uri, local)
        if element_type:
            f.static.append(f"_ = typeof({element_type});")

    is_template = "." not in local and local.endswith("Template")
    if is_template:
        in_template = True
        data_type = None
    if "." not in local and local == "Style":
        target = element.attrib.get("TargetType")
        style_target = cs_prefixed(target, prefixes, f.rel) if target else None

    for name, value in element.attrib.items():
        attr_uri, attr = split_tag(name)
        if any(part in attr_uri for part in IGNORED_NS_PARTS):
            continue
        if attr_uri == XAML:
            if attr == "Key":
                f.keys.add(value)
            elif attr == "Name" and not in_template and element_type:
                f.fields.append((element_type, value))
            elif attr == "DataType" and is_template:
                data_type = cs_prefixed(value, prefixes, f.rel)
            continue
        if attr_uri not in ("", PRESENTATION):
            continue

        if "." in attr:
            owner, prop = attr.split(".", 1)
            f.static.append(f"_ = nameof({cs_prefixed(owner, prefixes, f.rel)}.Get{prop});")
        elif "." not in local and local == "Setter" and attr == "Property":
            if style_target and "." not in value:
                f.static.append(f"_ = nameof({style_target}.{value});")
        elif element_type and "." not in local and (local, attr) not in SKIPPED_ATTRIBUTES:
            f.static.append(f"_ = nameof({element_type}.{attr});")

        for key in re.findall(r"\{(?:StaticResource|ThemeResource)\s+([^}\s]+)\s*\}", value):
            f.used_keys.append(key)

        stripped = value.strip()
        if stripped.startswith("{x:Bind") and stripped.endswith("}"):
            path = bind_path(stripped)
            if in_template:
                if data_type is None:
                    error(f.rel, f"{{x:Bind {path}}} inside a template without x:DataType")
                    continue
                expression = bind_expression(path, "d.", prefixes, f.rel)
                if expression:
                    f.templates.append((data_type, f"_ = {expression};"))
            else:
                expression = bind_expression(path, "", prefixes, f.rel)
                if expression:
                    f.instance.append(f"_ = {expression};")
        elif not in_template and re.match(r"^[A-Z]\w*_[A-Z]\w*$", stripped) and attr[0].isupper() and "." not in attr \
                and attr not in ("Text", "Content", "Header", "Title", "Tag", "PlaceholderText", "Label", "Name"):
            # By convention event handlers are named Element_Event.
            f.instance.append(f"_ = nameof({stripped});")

    for child in element:
        walk(f, child, prefixes, element_type, in_template, data_type, style_target)


def winui_keys(packages_props):
    version = re.search(r'Include="Microsoft\.WindowsAppSDK\.WinUI"\s+Version="([^"]+)"', open(packages_props).read())
    if not version:
        sys.exit("xaml_check: Microsoft.WindowsAppSDK.WinUI version not found in " + packages_props)
    root = os.environ.get("NUGET_PACKAGES") or os.path.join(os.path.expanduser("~"), ".nuget", "packages")
    pattern = os.path.join(root, "microsoft.windowsappsdk.winui", version.group(1), "lib", "**", "generic.xaml")
    files = glob.glob(pattern, recursive=True)
    if not files:
        print("xaml_check: WinUI's generic.xaml not found (run `dotnet restore` first); resource keys not checked")
        return None
    keys = set()
    for path in files:
        keys.update(re.findall(r'x:Key="([^"]+)"', open(path, encoding="utf-8", errors="replace").read()))
    return keys


XAML_LANGUAGE = "http://schemas.microsoft.com/winfx/2006/xaml"
DOUBLE_PROPERTIES = {"Width", "Height", "MinWidth", "MaxWidth", "MinHeight", "MaxHeight", "Spacing", "RowSpacing",
                     "ColumnSpacing", "FontSize", "Opacity"}
THICKNESS_PROPERTIES = {"Margin", "Padding", "BorderThickness"}
BRUSH_PROPERTIES = {"Foreground", "Background", "BorderBrush", "Fill", "Stroke"}


def expected_resource(element, attr):
    """The kind of resource a property takes, for the properties where a wrong kind only fails when the page loads
    (the XAML compiler accepts it): e.g. an x:Double given to ColumnDefinition.Width, which is a GridLength."""
    if (element, attr) in (("ColumnDefinition", "Width"), ("RowDefinition", "Height")):
        return "GridLength"
    if attr in DOUBLE_PROPERTIES:
        return "Double"
    if attr in THICKNESS_PROPERTIES:
        return "Thickness"
    if attr == "CornerRadius":
        return "CornerRadius"
    if attr in BRUSH_PROPERTIES:
        return "Brush"
    if attr == "Style":
        return "Style"
    return None


def check_resource_kinds(files):
    kinds = {}
    for f in files:
        for element in f.root.iter():
            key = element.attrib.get("{%s}Key" % XAML_LANGUAGE)
            if key and isinstance(element.tag, str):
                kinds[key] = element.tag.split("}")[-1]
    for f in files:
        for element in f.root.iter():
            if not isinstance(element.tag, str):
                continue
            local = element.tag.split("}")[-1]
            for attr, value in element.attrib.items():
                match = re.match(r"^\{(?:StaticResource|ThemeResource)\s+([^}\s]+)\s*\}$", value.strip())
                if not match or attr.startswith("{") or match.group(1) not in kinds:
                    continue
                expected, kind = expected_resource(local, attr), kinds[match.group(1)]
                if expected is None or kind == expected or (expected == "Brush" and kind.endswith("Brush")):
                    continue
                error(f.rel, f"{local}.{attr} takes a {expected}, but resource '{match.group(1)}' is a {kind} "
                             "(this compiles and then fails when the page loads)")


def main():
    app_dir, out_dir, packages_props = sys.argv[1:4]
    os.makedirs(out_dir, exist_ok=True)
    for old in glob.glob(os.path.join(out_dir, "*.g.cs")):
        os.remove(old)

    files = []
    for path in sorted(glob.glob(os.path.join(app_dir, "**", "*.xaml"), recursive=True)):
        rel = os.path.relpath(path, app_dir)
        if rel.split(os.sep)[0] in ("bin", "obj"):
            continue
        try:
            root, prefixes = parse(path)
        except ET.ParseError as e:
            error(rel, f"XML error: {e}")
            continue
        f = File(path, rel)
        f.root, f.prefixes = root, prefixes
        walk(f, root, prefixes, None, False, None, None)
        files.append(f)

    check_resource_kinds(files)
    app_keys = set().union(*(f.keys for f in files)) if files else set()
    framework_keys = winui_keys(packages_props)
    for f in files:
        if framework_keys is None:
            break
        for key in f.used_keys:
            if key not in app_keys and key not in framework_keys and not SYSTEM_KEY.match(key):
                error(f.rel, f"resource key '{key}' is defined neither in the app nor in WinUI")

    shared = ["// <auto-generated/> by scripts/xaml_check.py", "#nullable disable", "#pragma warning disable",
              "namespace XamlCheck", "{", "    internal sealed class BindingsStandIn",
              "    {", "        public void Update() { }", "        public void Initialize() { }",
              "        public void StopTracking() { }", "    }", "}"]
    with open(os.path.join(out_dir, "_Shared.g.cs"), "w") as out:
        out.write("\n".join(shared) + "\n")

    for index, f in enumerate(files):
        x_class = f.root.attrib.get(f"{{{XAML}}}Class")
        _, root_local = split_tag(f.root.tag)
        safe = re.sub(r"\W", "_", f.rel)
        lines = ["// <auto-generated/> by scripts/xaml_check.py from " + f.rel.replace(os.sep, "/"), "#nullable disable",
                 "#pragma warning disable"]
        if x_class:
            if not os.path.exists(f.path + ".cs"):
                error(f.rel, f"x:Class {x_class} has no code-behind file ({os.path.basename(f.path)}.cs)")
            namespace, name = x_class.rsplit(".", 1)
            lines += [f"namespace {namespace}", "{", USINGS, f"    partial class {name}", "    {",
                      "        public void InitializeComponent() { }"]
            if root_local != "Application":
                lines.append("        private global::XamlCheck.BindingsStandIn Bindings = new();")
        else:
            lines += ["namespace XamlCheck", "{", USINGS, f"    internal static class {safe}", "    {"]
        if x_class:
            for type_name, field in f.fields:
                lines.append(f"        private {type_name} {field};")
            lines.append("        private void __XamlInstance()")
            lines.append("        {")
            lines += [f"            {s}" for s in dict.fromkeys(f.instance)]
            lines.append("        }")
        elif f.instance:
            error(f.rel, "x:Bind or event handlers need an x:Class")
        for number, (data_type, statement) in enumerate(f.templates):
            lines.append(f"        private static void __XamlTemplate{number}({data_type} d) {{ {statement} }}")
        lines.append("        private static void __XamlStatic()")
        lines.append("        {")
        lines += [f"            {s}" for s in dict.fromkeys(f.static)]
        lines.append("        }")
        lines += ["    }", "}"]
        with open(os.path.join(out_dir, f"{index:03d}_{safe}.g.cs"), "w") as out:
            out.write("\n".join(lines) + "\n")

    if errors:
        print("\n".join("xaml_check: error: " + e for e in errors), file=sys.stderr)
        sys.exit(1)
    print(f"xaml_check: {len(files)} XAML files checked")


if __name__ == "__main__":
    main()
