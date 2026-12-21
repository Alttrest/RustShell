# RustShell development

After each user-requested update:
1. Build and run relevant tests.
2. Commit the project changes and push to the configured GitHub remote.
3. Open the latest successful RustShell build for the user. If the previous RustShell instance is running, close only that instance before launching the new build. Preserve Windows Explorer.
4. Report test results and any failures honestly.
