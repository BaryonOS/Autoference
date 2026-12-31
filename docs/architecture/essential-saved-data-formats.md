# Saved data: rules for later formats

A person can install an older version of the app over a newer one. The older version must
then see that a newer one wrote the data, leave it unchanged and say so. It cannot learn
this later, so every version after the first release keeps these rules.

| Rule | Why |
|---|---|
| Every change of a format raises the `user_version` of that database, also when only a table or column is added. | An older version compares this number. With the same number it takes an unknown table for damage, and a person may then replace the file. |
| The `application_id` is unique and starts with `AU` or `AF`. Only the preferences and the record of cold runs have none (0). | `newer_format` in `native/storage/src/lib.rs` ignores a file with another start. |
| The file stays an ordinary SQLite database that ends in `.sqlite3`, in the folders that `newer_data` in `essential/src-tauri/src/lib.rs` looks at. | The older version asks SQLite for the number. It cannot ask a file that SQLite does not open. |
| An encrypted database, or another kind of file, gets a new name and leaves the old file in place or removes it itself. | SQLite calls such a file "not a database". The older version takes that for damage. |

`tests/test_essential_saved_data_formats.py` checks the ids, the extension and that no
encrypting SQLite is built in. It cannot see whether a change forgot to raise the number:
the reader of a change to a table must check that.
