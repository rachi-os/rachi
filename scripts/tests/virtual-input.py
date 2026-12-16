#!/usr/bin/env python3
"""A virtual pointer and keyboard for a Wayland compositor that has none (a headless one).

The seat of a headless compositor offers no pointer and no keyboard, so no client is told of a press the
compositor is asked to make by command, and no surface ever has the keyboard. This speaks the wire
protocol itself (no library): it makes one pointer through `zwlr_virtual_pointer_manager_v1` and one
keyboard through `zwp_virtual_keyboard_manager_v1`, and keeps both for as long as it runs, because a seat
that loses its keyboard takes the focus from every surface. The compositor is the one `WAYLAND_DISPLAY`
names under `XDG_RUNTIME_DIR`.

Usage: virtual-input.py <layout width> <layout height>

Commands come one a line on the standard input; each is answered by a line `done`:
    press <x> <y>   the left button is pressed and released at that point of the layout
    escape          the Escape key is pressed and released
"""

import os
import socket
import struct
import sys
import time

DISPLAY = 1
REGISTRY = 2
BUTTON_LEFT = 0x110
KEY_ESCAPE = 1
POINTERS = "zwlr_virtual_pointer_manager_v1"
KEYBOARDS = "zwp_virtual_keyboard_manager_v1"
SEAT = "wl_seat"
# The smallest keymap that names the one key pressed here; the keycode is the kernel's plus 8.
KEYMAP = """xkb_keymap {
xkb_keycodes "one" { minimum = 8; maximum = 255; <ESC> = 9; };
xkb_types "one" { virtual_modifiers NumLock; type "ONE_LEVEL" { modifiers = none; map[None] = Level1; level_name[Level1] = "Any"; }; };
xkb_compatibility "one" { };
xkb_symbols "one" { key <ESC> { [ Escape ] }; };
};
"""


def message(target, opcode, payload=b""):
    return struct.pack("<IHH", target, opcode, 8 + len(payload)) + payload


def text(value):
    raw = value.encode() + b"\0"
    return struct.pack("<I", len(raw)) + raw + b"\0" * (-len(raw) % 4)


def stamp():
    return int(time.monotonic() * 1000) & 0xFFFFFFFF


class Connection:
    def __init__(self):
        path = os.path.join(os.environ["XDG_RUNTIME_DIR"], os.environ["WAYLAND_DISPLAY"])
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.connect(path)
        self.pending = b""
        # An object gets the next number: the compositor refuses one that leaves a gap.
        self.last = REGISTRY
        self.globals = {}

    def fresh(self):
        self.last += 1
        return self.last

    def events(self):
        """The events that have arrived, as (object, opcode, payload); blocks for the first."""
        self.pending += self.socket.recv(65536)
        found = []
        while len(self.pending) >= 8:
            target, opcode, size = struct.unpack_from("<IHH", self.pending)
            if len(self.pending) < size:
                break
            found.append((target, opcode, self.pending[8:size]))
            self.pending = self.pending[size:]
        return found

    def note(self, target, opcode, payload):
        if target == DISPLAY and opcode == 0:
            raise SystemExit("virtual-input: the compositor refused: " + repr(payload))
        if target == REGISTRY and opcode == 0:
            name, length = struct.unpack_from("<II", payload)
            self.globals[payload[8 : 8 + length - 1].decode()] = name

    def settle(self):
        """Sends a sync and reads until the compositor has answered it: everything before it is done."""
        waited = self.fresh()
        self.socket.sendall(message(DISPLAY, 0, struct.pack("<I", waited)))
        while True:
            for target, opcode, payload in self.events():
                if target == waited:
                    return
                self.note(target, opcode, payload)

    def send(self, data, descriptor=None):
        if descriptor is None:
            self.socket.sendall(data)
        else:
            rights = (socket.SOL_SOCKET, socket.SCM_RIGHTS, struct.pack("i", descriptor))
            self.socket.sendmsg([data], [rights])

    def bind(self, interface):
        if interface not in self.globals:
            raise SystemExit("virtual-input: the compositor has no " + interface)
        bound = self.fresh()
        self.send(message(REGISTRY, 0, struct.pack("<I", self.globals[interface]) + text(interface) + struct.pack("<II", 1, bound)))
        return bound


def make_pointer(connection):
    manager = connection.bind(POINTERS)
    pointer = connection.fresh()
    connection.send(message(manager, 0, struct.pack("<II", 0, pointer)))
    return pointer


def make_keyboard(connection):
    manager = connection.bind(KEYBOARDS)
    seat = connection.bind(SEAT)
    keyboard = connection.fresh()
    connection.send(message(manager, 0, struct.pack("<II", seat, keyboard)))
    keymap = KEYMAP.encode() + b"\0"
    descriptor = os.memfd_create("keymap")
    os.write(descriptor, keymap)
    connection.send(message(keyboard, 0, struct.pack("<II", 1, len(keymap))), descriptor)
    os.close(descriptor)
    return keyboard


def press(connection, pointer, extent, point):
    connection.send(message(pointer, 1, struct.pack("<IIIII", stamp(), point[0], point[1], extent[0], extent[1])))
    connection.send(message(pointer, 4))
    connection.settle()
    for state in (1, 0):
        connection.send(message(pointer, 2, struct.pack("<III", stamp(), BUTTON_LEFT, state)))
        connection.send(message(pointer, 4))
        connection.settle()
        time.sleep(0.05)


def escape(connection, keyboard):
    for state in (1, 0):
        connection.send(message(keyboard, 1, struct.pack("<III", stamp(), KEY_ESCAPE, state)))
        connection.settle()
        time.sleep(0.05)


def main(arguments):
    if len(arguments) != 2:
        raise SystemExit(__doc__)
    extent = (int(arguments[0]), int(arguments[1]))
    connection = Connection()
    connection.send(message(DISPLAY, 1, struct.pack("<I", REGISTRY)))
    connection.settle()
    pointer = make_pointer(connection)
    keyboard = make_keyboard(connection)
    connection.settle()
    # The clients learn what the seat has now; they take it before the first command.
    time.sleep(0.3)
    print("ready", flush=True)
    for line in sys.stdin:
        words = line.split()
        if words[:1] == ["press"] and len(words) == 3:
            press(connection, pointer, extent, (int(words[1]), int(words[2])))
        elif words == ["escape"]:
            escape(connection, keyboard)
        else:
            raise SystemExit("virtual-input: not a command: " + line.strip())
        print("done", flush=True)


if __name__ == "__main__":
    main(sys.argv[1:])
