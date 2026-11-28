# Sync design

Cairn does not sync yet. Sync is phase 4 of the [roadmap](roadmap.md), and
this design is the plan for it.

## Requirements

- You choose the sync method: your own server, a folder sync tool, a cloud
  drive, git, or a hosted Cairn service.
- A hosted service cannot read your data.
- Every file syncs, and that includes the inbox. A capture that you make on
  the phone reaches every device.
- A merge keeps the order of lines in a todo list.
- A merge never loses a task.

## The device merges, and the remote only stores files

`cairn-core` does every merge on the device. A remote is file storage with
four operations:

| Operation | Purpose |
|---|---|
| list | Get the names and the versions of the remote files |
| get | Download a file |
| put-if-unchanged | Upload a file. The upload fails if the remote file changed after the device read it. |
| delete | Remove a file |

An adapter implements these operations for one sync method.

| Sync method | Adapter |
|---|---|
| WebDAV, for example Nextcloud or your own server | WebDAV adapter |
| S3-compatible storage | S3 adapter |
| Hosted Cairn service | The same protocol as one of the adapters above, with accounts |
| Syncthing, iCloud Drive, or a Dropbox folder | None. See [Folder mode](#folder-mode). |
| Git | Git adapter, built last |

`cairn serve` is a small server that implements WebDAV and hosts the web
app. With `cairn serve`, you can host your own sync and install nothing
else.

The put-if-unchanged operation prevents one device from overwriting the
upload of another device. The second device gets a failure, merges, and
uploads again. Merges therefore happen one at a time, and every device ends
with the same result.

### Folder mode

In folder mode, a folder sync tool moves the files and Cairn does not sync.
Cairn works on the local folder and does three things to keep the files
safe:

- Cairn writes each file atomically, so the sync tool never reads a partial
  file.
- Cairn watches the vault, so changes from other devices appear.
- Cairn finds the conflict copies that the sync tool creates and merges
  them. A conflict copy is the second version of a file that the sync tool
  keeps when two devices changed the same file.

### Limits of each platform

- **Web.** A browser cannot read a local synced folder. The web app keeps a
  copy of the vault in browser storage. The web app syncs through WebDAV,
  `cairn serve`, or the hosted service.
- **iOS.** Folder mode uses the Files picker. The folder can be in iCloud
  Drive, or a Syncthing app from another developer can provide it.
- **Git on phones.** The app must include a git library and must manage
  credentials. The git adapter costs the most to build, so it comes last.

## How a merge works

The sync engine keeps a base copy of every file on the device. The base
copy is the file as it was after the last successful sync. A merge uses
three versions: the base copy, the local file, and the remote file. With
the base copy, the merge can tell an addition on one side from a deletion
on the other side.

The sync engine keeps base copies in folder mode too. A conflict copy from
Syncthing therefore gets a three-way merge.

### A todo list merges as an ordered list of tasks

1. **Match the tasks across the three versions.** Identical lines match,
   even if a line moved. The merge matches an edited line by similarity and
   by position.
2. **Merge the text of each task.** If one side edited the task, the merge
   takes that edit. If both sides edited the task differently, the merge
   keeps both versions on adjacent lines and marks them for you.
3. **Merge the order.**
   - If only one side changed the order, the merge uses that order.
   - The merge puts a task that one side added next to the same neighbors
     that the task had on that side.
   - If both sides changed the order of the same lines, a fixed rule picks
     one side.
4. **Keep every line.** When the merge cannot decide, it keeps both
   versions.

The common case is an append, and appends merge without conflicts. If you
add captures to `inbox.txt` on two devices, the merged inbox has all of
them.

#### Tasks have no ids

An `id:` tag on every line would make the match in step 1 exact. Cairn
does not add ids, for two reasons. An id on every task makes the file
harder to read. A task that you type in another editor has no id, so the
merge must match by content even if Cairn adds ids.

The cost is one rare case. One device moves a task. Before the next sync,
another device rewrites most of the same task. The match in step 1 can then
fail. The result has the old text in the new position and the new text in
the old position. You delete the duplicate by hand. You do not lose a
task.

If this case turns out to be common, Cairn can add optional ids later.
The file format does not need to change.

#### Why the merge is not a CRDT

A CRDT, a conflict-free replicated data type, is a data structure that
merges concurrent edits without conflicts. A sequence CRDT would merge the
rare case above without a duplicate.

A CRDT keeps its own record of every edit, and that record becomes the real
data. The text files become an export of the record. You could then no
longer edit the files in other tools. One person with a few devices makes
few concurrent edits to the same file, and those edits are small. A
three-way merge is enough.

### A note merges as text

A note gets a three-way merge by line. If both sides changed the same
lines, Cairn saves the remote version as a conflict copy next to the note
and tells you.

### An attachment does not merge

Cairn does not merge binary files. If both sides changed an attachment,
Cairn keeps both files. A phone downloads an attachment when you open it.

## End-to-end encryption

End-to-end encryption comes after the first release. The layout of the
files on a remote allows for encryption from the start, so the feature will
not need a migration.

- Encryption is a setting of one remote. The device encrypts the contents
  and the name of each file before upload.
- The device derives the key. The key never leaves your devices.
- The local vault is always plain text.
- On your own trusted server, you can turn encryption off. The remote then
  holds plain files that any tool can edit.
- On the hosted service, encryption is always on.

One alternative was a hosted service that stores nothing and only relays
data between devices. A relay works only while two devices are online at
the same time, and a phone does not let an app stay connected in the
background. A service that stores encrypted files gives the same privacy,
and sync works when only one device is online.

## Open questions

- How does the merge measure the similarity of two lines, and what is the
  threshold for a match?
- Which side wins when both sides changed the order of the same lines?
- Which key derivation and which file format do encrypted remotes use?
