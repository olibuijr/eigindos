# fix for screen readers
if grep -Fqa 'accessibility=' /proc/cmdline &> /dev/null; then
    setopt SINGLE_LINE_ZLE
fi

~/.automated_script.sh

# first console: the EigindOS installer (graphical in a sway kiosk, text as fallback); other consoles keep a normal shell
if [[ $(tty) == /dev/tty1 && -z ${EIGINDOS_NO_AUTOSTART:-} ]]; then
    eigindos-live-start
fi
