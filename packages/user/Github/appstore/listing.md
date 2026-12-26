# GitHub

Connect a GitHub.com repository once and choose which Psibase apps can use it. Browse branches, see which apps can fetch or push, and revoke access from one place.

## Getting started

1. Sign in to Home. Enter the repository as `owner/repository`.
2. Choose **Fetch only** or **Fetch and push**. Create a fine-grained GitHub token limited to that repository with the corresponding Contents permission.
3. Select **Connect in Vault**. Enter your token in Vault and choose its limits.
4. When an app requests access, review its account, repository and scope before you approve.

Your repository token stays behind Vault and Supervisor. Apps with fetch access can read private files and history. Push access can also create branches and advance them without force. Connected apps work while the GitHub page is closed.

This independent connector requires an internet connection for GitHub operations. It is unaffiliated with GitHub, Inc.
