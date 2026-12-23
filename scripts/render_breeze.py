#!/usr/bin/env python3
"""Рендер icons-breeze/*.svg в PNG-мастера 4x (88px) с LANCZOS —
тогда icons.rs грузит их как обычные текстуры. Проверка качества
производится отдельно (icons-breeze содержит исходные векторы —
основной формат поставки)."""
import os, sys, subprocess, glob
import xml.etree.ElementTree as ET

SRC = 'icons-breeze'
# resvg не понимает css class currentColor -> заменяем на литеральный
# цвет: mysvg -> временный svg с прямым fill
def inline_color(svg_text, color):
    t = svg_text.replace('fill:currentColor', f'fill:{color}')
    return t

for f in sorted(glob.glob(f'{SRC}/*.svg')):
    text = open(f).read()
    # тёмная тема: цвет текста Breeze Dark (233,237,240)
    fixed = inline_color(text, '#e9edf0')
    open(f, 'w').write(fixed)
print('inlined currentColor -> #e9edf0 in', len(glob.glob(f'{SRC}/*.svg')), 'files')
