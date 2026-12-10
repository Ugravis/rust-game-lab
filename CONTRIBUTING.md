# Contributing

## Branches (Git flow)

| Branch | From | Merges into | Purpose |
|---|---|---|---|
| `main` | — | — | Released versions only. Protected. |
| `develop` | `main` | — | Integration branch, default. Protected. |
| `feature/<name>` | `develop` | `develop` | New work |
| `fix/<name>` | `develop` | `develop` | Non-urgent bug fix |
| `release/<x.y.z>` | `develop` | `main` and `develop` | Release preparation |
| `hotfix/<x.y.z>` | `main` | `main` and `develop` | Urgent fix on a release |

Names: lowercase kebab-case, e.g. `feature/vehicle-suspension`.
Protected branches accept changes only through pull requests with green CI. No direct push, no force push.

## Commits

[Conventional Commits](https://www.conventionalcommits.org):

```
<type>(<optional scope>): <description>
```

Types: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`, `revert`.
Scope: the crate or domain, e.g. `feat(vehicles): add raycast suspension`.
Breaking change: `feat(core)!: ...` plus a `BREAKING CHANGE:` footer.

## Pull requests

- Title follows Conventional Commits (checked by CI): it becomes the merge commit's title.
- Every pull request is merged with a **merge commit** (squash and rebase merges are disabled): the branch's commits are kept, so each must be a meaningful Conventional Commit.
- `release/*` and `hotfix/*` → `main`: then tag `vX.Y.Z` on `main` and merge back into `develop`.
- Merged branches are deleted automatically.
- Label with one `type:` and the relevant `area:` labels.
- Performance-sensitive changes include measurements from `cargo perf`.

## Before pushing

```sh
cargo fmt --all
cargo lint
cargo test --workspace
```

## Versioning

[Semantic Versioning](https://semver.org). Pre-1.0: minor bumps may break things.
