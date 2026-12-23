# A Linux desktop in memory for scripts/dev/touch-linux/run.sh: an X server without a screen, a window manager, GTK 3
# and 4 with their accessibility, the mouse by hand, and uv for Dexter's client.
FROM debian:trixie-slim
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    xvfb openbox xdotool dbus at-spi2-core python3-gi python3-xlib gir1.2-gtk-3.0 gir1.2-gtk-4.0 fonts-dejavu-core \
    curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=ghcr.io/astral-sh/uv:0.13.5 /uv /usr/local/bin/uv
RUN useradd --create-home tester
USER tester
WORKDIR /home/tester
