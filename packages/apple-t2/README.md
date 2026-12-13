# apple-t2

Prebuilt packages copied from the T2 MacBook (owner decision 2026-12-13: bundle Apple's Wi-Fi/Bluetooth firmware in the ISO):

- apple-bcm-firmware 14.0-1: Broadcom Wi-Fi/Bluetooth firmware extracted from macOS (Apple's licence; not redistributable by Arch).
- t2bce_audio-alsa-ucm-conf 0.5.r5.a02d231-3: ALSA UCM for the t2bce_audio driver (provides apple-t2-audio-config); keeps the
  speaker and mic PCMs alive across jack changes. Proven on the MacBookPro15,1.

Refresh from the mac: copy /var/cache/pacman/pkg/{apple-bcm-firmware,t2bce_audio-alsa-ucm-conf}-*.pkg.tar.zst here.
