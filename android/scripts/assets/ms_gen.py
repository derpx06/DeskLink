"""Rewrites the icon drawables from Material Symbols Rounded Android vectors (google/material-design-icons,
symbols/android/<name>/materialsymbolsrounded/<name>[_fill1]_24px.xml, Apache-2.0).
usage: ms_gen.py <dir with the downloaded <name>[_fill1].xml> <res/drawable>"""
import re, sys, os
sys.path.insert(0, os.path.dirname(__file__))
from ms_map import M
A, R = sys.argv[1], sys.argv[2]
for name, v in M.items():
    shortcut = v.endswith('!'); n, _, var = v.rstrip('!').partition(':')
    src = open(f"{A}/{n}{'_fill1' if var else ''}.xml").read()
    path = ''.join(re.findall(r'android:pathData="([^"]+)"', src))
    f = f"{R}/{name}.xml"; s = open(f).read()
    w = re.search(r'android:width="(\w+)"', s).group(1); h = re.search(r'android:height="(\w+)"', s).group(1)
    tint = re.search(r'android:tint="([^"]*)"', s)
    fills = [x for x in re.findall(r'android:fillColor="([^"]*)"', s) if x != '#00000000']
    fill = fills[0] if fills else '@android:color/white'
    if tint: fill = '@android:color/white'
    if fill.startswith('?'):  # a theme-attribute fill is a tint: same look, and it also resolves where the attribute is not themed
        tint = re.match(r'(.*)', '?attr/colorControlNormal'); fill = '@android:color/white'
    t = f'    android:tint="{tint.group(1)}"\n' if tint else ''
    if shortcut:
        body = f'''    <path
        android:fillColor="@android:color/white"
        android:pathData="M0,0h960v960h-960z" />
    <group
        android:pivotX="480"
        android:pivotY="480"
        android:scaleX="0.62"
        android:scaleY="0.62">
        <path
            android:fillColor="@android:color/black"
            android:pathData="{path}" />
    </group>
'''
    else:
        body = f'''    <path
        android:fillColor="{fill}"
        android:pathData="{path}" />
'''
    open(f, 'w').write(f'''<?xml version="1.0" encoding="utf-8"?>
<!-- Material Symbols Rounded "{n}", weight 400{", fill 1" if var else ""} (Apache-2.0). See docs/ASSETS.md. -->
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="{w}"
    android:height="{h}"
{t}    android:viewportWidth="960"
    android:viewportHeight="960">
{body}</vector>
''')
print(len(M))
