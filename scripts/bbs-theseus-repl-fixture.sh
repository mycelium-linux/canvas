#!/bin/sh
# Clearly labelled fixture REPL for the isolated Canvas BBS presentation
# qualification. Runs on a real PTY (Canvas owns the pty + libghostty grid).
# The Kitty graphic is the exact stream produced by the Soil/Journals adapter
# (`kitten icat --transfer-mode stream --passthrough none ...`) for a labelled
# fixture asset. No live BBS session, network, credential or user data is read.
set -eu
printf '\033[2J\033[H'
printf '\033[38;2;61;220;151mTheseus / Soil REPL\033[0m  \033[38;2;245;180;80m[FIXTURE PTY]\033[0m\r\n'
printf '\033[2mdesktop=fpl · project=mission-control · space=bbs-main · session=theseus-repl\033[0m\r\n'
printf '\033[2mNo live activation · real pty + libghostty-vt cell state + Kitty graphics fixture\033[0m\r\n\r\n'
printf '\033[38;2;120;200;255msoil>\033[0m (+ 40 2)\r\n'
printf '\033[38;2;220;230;240m42\033[0m\r\n\r\n'
printf '\033[38;2;120;200;255msoil>\033[0m (bbs/profile :inspect)\r\n'
printf '(:desktop "fpl" :project "mission-control" :space "bbs-main"\r\n :owner "Hysteresis/Soil (profile) · Pi (native plumbing)"\r\n :qualification "isolated fixture · no live activation")\r\n\r\n'
if [ -n "${BBS_KITTY_SEQUENCE:-}" ] && [ -r "${BBS_KITTY_SEQUENCE}" ]; then
  printf '\033[38;2;120;200;255msoil>\033[0m (journals/present-kitty :fixture)\r\n'
  printf '\033[38;2;245;180;80mJournals Kitty graphic (actual kitten icat stream):\033[0m\r\n'
  cat "${BBS_KITTY_SEQUENCE}"
  printf '\033[34;1H\033[38;2;120;200;255msoil>\033[0m (interactive-input-ready) '
else
  printf '\033[38;2;245;180;80mKitty sequence path unavailable (BBS_KITTY_SEQUENCE unset)\033[0m\r\n'
  printf '\033[38;2;120;200;255msoil>\033[0m '
fi
while IFS= read -r line; do
  printf '\r\n\033[38;2;160;200;170m=> fixture echo:\033[0m %s\r\n' "$line"
  printf '\033[38;2;120;200;255msoil>\033[0m '
done
