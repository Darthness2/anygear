#!/bin/sh
# Applies AnyGear's device rules now, so devices plugged in already can be opened without
# unplugging them or restarting.
udevadm control --reload-rules 2>/dev/null || true
udevadm trigger --subsystem-match=hidraw 2>/dev/null || true
exit 0
