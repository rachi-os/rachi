# Files of the lock screen

| File | Goes to | Does |
|---|---|---|
| `rachi-lock` | `/etc/pam.d/` | the PAM service `rachi-lock`: the stack that `rachi-lock-auth` runs for the user of the lock |

The program `rachi-lock-auth` goes to `/usr/bin`. The file is a configuration file of the package (the owner
may edit it; a package update keeps the edit). Why the auth stack is not `include system-auth`, and which values
are still only proposed (owner 9), is in `tools/rachi-lock-auth/README.md`.
