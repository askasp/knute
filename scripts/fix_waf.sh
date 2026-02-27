#!/bin/bash
# Fix ex_termbox waf build for Python 3.11+
# Run after `mix deps.get` or `mix deps.clean ex_termbox`

WAF_DIR="deps/ex_termbox/c_src/termbox/.waf3-2.0.14-e67604cd8962dbdaf7c93e0d7470ef5b/waflib"

if [ ! -d "$WAF_DIR" ]; then
  echo "waf directory not found. Run 'mix deps.get' first."
  exit 1
fi

# Fix 1: Replace imp module with types (Python 3.12+ removed imp)
sed -i 's/import os,re,imp,sys/import os,re,sys,types/' "$WAF_DIR/Context.py"
sed -i 's/module=imp\.new_module/module=types.ModuleType/' "$WAF_DIR/Context.py"

# Fix 2: Remove 'U' from file open mode (Python 3.11+ removed universal newlines mode)
sed -i '/def readf/,/m+=.b./{/if sys\.hexversion/i\\tm=m.replace("U","")
}' "$WAF_DIR/Utils.py" 2>/dev/null

# Simpler approach: just do the sed replace
sed -i "s/def readf(fname,m='r',encoding='latin-1'):/def readf(fname,m='r',encoding='latin-1'):\n\tm=m.replace('U','')/" "$WAF_DIR/Utils.py" 2>/dev/null

echo "waf patched for Python 3.11+ compatibility"
