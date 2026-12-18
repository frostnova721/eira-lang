# Scrolls, projects and relics

## Tether two scrolls

Save the following spell in `library.eira`. Use `forge` to make its public
visibility explicit. Use `secret` for helpers private to the scroll.

```eira
forge spell answer():: Num {
    release 42;
}
```

In the same directory, create `main.eira`.

```eira
tether "library.eira" bind lib;
chant lib.answer();
```

Run `eira ./main.eira`. The `./` matters because a bare filename can
cause sibling imports to resolve from the filesystem root. You should see
`42`. With `tether "library.eira";` you can call `answer()` directly.

A namespace like `lib` keeps names from different scrolls apart. Each
scroll keeps its own globals. Keep executable statements such as `chant`
in the entry scroll and put declarations in imported scrolls.

## Give the project an entry point

Save this `essence.toml` beside the two scrolls.

```toml
[archive]
name = "lantern"
incarnation = "1"
root = "."
entry = "./main.eira"
```

Run `eira` from that directory. Eira searches for `essence.toml` starting
in the current directory and walking upwards. `entry` selects the scroll
to run when you omit a filename. A library can omit its entry.

## Share a local library

A **relic** is a dependency declared in the manifest. To use a sibling
directory named `provins`, add this table to the project manifest.

```toml
[relics]
provins = { path = "../provins" }
```

The path is relative to the declaring manifest. If the library's own
`[archive]` sets `root = "lib"`, then `tether provins.network;` looks
for `provins/lib/network.eira` inside the parent directory. A public
[ethereal spell](ethereal.md) called `get` there has the host name
`provins.network.get`.
