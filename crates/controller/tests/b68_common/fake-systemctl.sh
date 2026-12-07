#!/bin/sh
# `systemctl --user is-active llama-qwen36`: active when the file __F__/gpu-busy exists.
F=__F__
echo "$*" >> $F/systemctl.log
case "$*" in
  *is-active*)
    if [ -f $F/gpu-busy ]; then echo active; exit 0; fi
    echo inactive; exit 3;;
esac
exit 0
