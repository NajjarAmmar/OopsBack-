# Manual tests

Checks that automatic tests cannot do. Use only files made for the test.

## Online-only OneDrive files are never downloaded (SR-012)

You need OneDrive, signed in, with Files On-Demand turned on.

1. Create a test folder with two identical 20 MB files. Use the real path of
   your OneDrive folder if it is different:

   ```powershell
   $t = "$env:OneDrive\OopsBackTest"
   New-Item -ItemType Directory $t
   $bytes = [byte[]]::new(20MB)
   [Random]::new(1).NextBytes($bytes)
   [IO.File]::WriteAllBytes("$t\a.bin", $bytes)
   [IO.File]::WriteAllBytes("$t\b.bin", $bytes)
   ```

2. Wait until both files show a green tick in File Explorer.
3. Scan while they are local. Expect one group and exit code 0:

   ```powershell
   cargo run -p oopsback-cli -- dupes $t
   ```

4. In File Explorer, right-click both files and choose **Free up space**. Wait
   until both show a blue cloud.
5. Scan again. Expect:
   - no groups, and `Online-only files: 2`
   - both files **still show a blue cloud**
   - in Properties, **Size on disk** is still 0 bytes
6. Right-click only `a.bin`, choose **Always keep on this device**, and wait for
   the green tick. Scan again. Expect `Online-only files: 1`, no groups, and
   `b.bin` still showing a blue cloud.
7. Check the other commands while `b.bin` is online-only:

   ```powershell
   cargo run -p oopsback-cli -- search $t
   cargo run -p oopsback-cli -- clean "$t\a.bin" --in $t
   ```

   Expect `search` to mark `b.bin` as online-only, `clean` to delete nothing and
   count one online-only file, and `b.bin` to still show a blue cloud.
8. Choose **Always keep on this device** for `b.bin` too, and run `clean` again.
   Expect `b.bin` in the list with a cloud warning. Both files must still exist.
9. Delete the `OopsBackTest` folder yourself in File Explorer.

If a cloud icon changes to a green tick because of a scan, the test failed. Stop
using `dupes` on OneDrive folders until it is fixed.

## Recycle a copy and restore it (SR-002)

This uses your real Recycle Bin, but only with files made here. The commands turn
on the `recycle-bin` feature for this one run. Use a normal folder, not one inside
`AppData` or next to a program.

1. Create two identical files:

   ```powershell
   $t = "$HOME\Documents\OopsBackRecycleTest"
   New-Item -ItemType Directory $t
   Set-Content "$t\keep.txt" "OopsBack test"
   Copy-Item "$t\keep.txt" "$t\copy.txt"
   ```

2. Run `clean` with `--recycle`:

   ```powershell
   cargo run -p oopsback-cli --features recycle-bin -- clean "$t\keep.txt" --in $t --recycle
   ```

3. Type `1`, then `no`. Expect "Nothing was recycled." Both files still exist.
4. Run it again. Type `1`, then `yes`. If Documents is synced, expect a second
   question. Expect `recycled` and `1 recycled, 0 skipped, 0 failed`.
5. Open the Recycle Bin, right-click `copy.txt` from `OopsBackRecycleTest`, and
   choose **Restore**. Do not empty the bin.
6. Check that `copy.txt` is back and still says "OopsBack test".
7. Delete the `OopsBackRecycleTest` folder yourself.

## Windows never deletes for good (G6)

These are the cases that are not proven yet. **Pass both before switching on
recycling.** A failed test loses only the test file.

**A. Recycle Bin switched off**

1. Create the two files as above.
2. Right-click the Recycle Bin, choose **Properties**, and select the drive of your
   test folder. Write down the current setting. Choose **Don't move files to the
   Recycle Bin**, then **Apply**. Files already in the bin stay there. Until step 4,
   do not delete anything else.
3. Run step 2 above, and type `1`, then `yes`. Expect `FAILED` with a reason, and
   `copy.txt` **still in the folder**.
4. Put the old setting back.

**B. USB stick**

1. On a stick with nothing important on it, create a folder with the two files, and
   run `clean` on it with `--recycle`.
2. Expect one of these, with `copy.txt` never lost:
   - It is refused before the questions. This is normal on FAT32 and exFAT, which
     cannot list hidden extra data. Then repeat with a stick formatted as NTFS.
   - `FAILED`, and `copy.txt` is still there.
   - `recycled`, and `copy.txt` can be restored from the Recycle Bin.

If you ever see "it is gone, but not in the Recycle Bin", the test failed: leave
recycling switched off.
