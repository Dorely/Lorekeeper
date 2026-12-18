# Contributing to Lorekeeper

Use [VISION.md](VISION.md) for product direction, the
[architecture map](docs/architecture.md) for current contracts, and
[AGENTS.md](AGENTS.md) for the repository workflow.

Lorekeeper is source available under the two alternatives in [LICENSE](LICENSE).
By submitting a contribution, you confirm that you have the right to contribute
it and offer it under both of those same licenses. Third-party code or assets
must retain their own license and provenance and pass the distribution policy.
Do not copy material whose redistribution rights are uncertain.

For a bug, open an [issue](https://github.com/Dorely/Lorekeeper/issues) with the
app version, operating system, reproducible steps, expected behavior, and a small
synthetic example. Keep manuscripts, databases, provider credentials, OAuth
tokens, and private diagnostic detail out of public issues and pull requests.
Use the private reporting route in [SECURITY.md](SECURITY.md) for vulnerabilities.

Discuss substantial changes before implementation. Keep contributions focused,
trace callers and consumers, and update the owning documentation. Describe the
behavior, risks, checks performed and any remaining validation in the pull request.

Follow the [verification policy](docs/architecture/validation-documentation.md)
and [build instructions](README.md). Select checks by impact. Protect durable
contracts with focused tests and leave UI behavior and changing product choices
out of the suite. Documentation changes need static checks. Phase completion and
releases require full verification.

Use disposable synthetic data. Obtain explicit authorization before startup,
UI or live integration exercises. Protect working projects, history, credentials
and running instances. Stop the processes you started.
