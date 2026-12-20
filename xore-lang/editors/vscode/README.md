# xore for VS Code / VSCodium

Syntax highlighting for the xore language (`.xore`, `.xro`, `.xrh`): keywords, types,
`f"..."` strings with highlighted `{...}` values, escapes, numbers, comments and `#included`.

It also adds the `$xore` problem matcher, so errors from `xore build` show up in the editor.
Example `.vscode/tasks.json`:

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "label": "xore build",
      "type": "shell",
      "command": "xore build ${file}",
      "group": { "kind": "build", "isDefault": true },
      "problemMatcher": "$xore"
    }
  ]
}
```
