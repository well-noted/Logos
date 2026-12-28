# Publishing to GitHub

After `logos publish ... --github DIR` (or the Publish dialog's git-repository option) makes a
local repository in CoMSES's layout, committed and tagged `vVERSION`, Logos can also create the
repository on GitHub and push it. This uses the GitHub command-line tool, `gh`, with the login
you made yourself (`gh auth login`). Logos never reads, asks for, or stores a token or password;
if `gh` is missing or not signed in, it says so and stops.

The repository is always created **private**. There is no action in Logos that makes it public:
change its visibility on GitHub when you want CoMSES to import it (CoMSES imports public
repositories only).

## In the app

In the Publish dialog, after the packages are made with the git-repository option, the "Push to
GitHub (private)" section shows the owner (your `gh` account), the repository name (from the
model's name), and a checkbox for a release. The button asks first, stating the owner, the
repository, that it is private, and what is pushed (the branch `main` and the tag), and only then
runs `gh`. Success shows the repository's URL; a failure shows the exact error.

## At the command line

```
logos publish FOLDER --github DIR --push OWNER/NAME [--release]
```

`--push` needs `--github`; `--release` needs `--push` and attaches the package zip to a GitHub
release of the tag. A name that is already taken is refused before anything is created.

## For scripts and agents (`publish.package`)

The capability takes `push` (`OWNER/NAME`), `release` and `confirmPush`. Without `confirmPush:
true` nothing is pushed and the error says what would be: the user's yes comes first.
