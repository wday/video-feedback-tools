# vendor/

Third-party dependencies managed as git submodules.

| Directory | Upstream | Pin | Purpose |
|-----------|----------|-----|---------|
| `ffgl-rs/` | [wday/ffgl-rs](https://github.com/wday/ffgl-rs) | branch `fix/restore-host-gl-state` | FFGL Rust bindings + ISF build pipeline |
| `ffgl/` | [resolume/ffgl](https://github.com/resolume/ffgl) | FFGL 2.x SDK | Resolume FFGL C++ headers used by `ffgl-core` |

## Updating submodules

```bash
# Initialize after clone
git submodule update --init --recursive

# Update a submodule to a new commit
cd vendor/ffgl-rs
git fetch origin
git checkout <new-commit>
cd ../..
git add vendor/ffgl-rs
git commit -m "vendor: bump ffgl-rs to <commit>"
```
