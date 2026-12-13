# Project handoff

This checkout starts as an unconfigured Plot. Read the brief before editing.
If product code already exists, audit it first and preserve its conventions.

On a new branch, replace this guide with the product goal, hard boundaries,
known pitfalls, exact setup and check commands, and links to deeper docs.
Build the smallest observable user outcome and a test for it. Run the same
checks locally and in CI. Replace the README with a working quickstart.
Replace both images in .github/readme/ (icon.png and hero.webp), their alt text,
and the template link. Show a real example of the project in the hero.
Record remaining decisions in the PR. Leave publishing and deployment to
the repository owner unless explicitly authorized.

## Community handoff

Before publication, confirm the license and attribution with the owner.
Set a working private reporting route. Add community links only when supplied.
Retain the community links in the new README. Update the security scope,
supported versions and accessibility notes to reflect the actual product.
Add stack-specific Dependabot entries once the package manager is known.
Retire the project brief form after bootstrap if it no longer serves a purpose.
