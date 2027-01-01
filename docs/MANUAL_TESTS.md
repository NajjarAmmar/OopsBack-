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

## Move a copy into quarantine and back (SR-023)

Use a normal folder, not one inside `AppData` or next to a program.

1. Create two identical files, and give the copy some hidden data:

   ```powershell
   $t = "$HOME\Documents\OopsBackQuarantineTest"
   New-Item -ItemType Directory $t
   Set-Content "$t\keep.txt" "OopsBack test"
   Copy-Item "$t\keep.txt" "$t\copy.txt"
   Set-Content "$t\copy.txt" -Stream hidden "hidden text"
   ```

2. Run `clean` with `--quarantine`:

   ```powershell
   cargo run -p oopsback-cli -- clean "$t\keep.txt" --in $t --quarantine
   ```

3. Type `1`, then `no`. Expect "Nothing was moved." Both files still exist.
4. Run it again. Type `1`, then `yes`. If Documents is synced, expect a second
   question. Expect `1 quarantined, 0 skipped, 0 failed`, and `copy.txt` gone.
5. Run `cargo run -p oopsback-cli -- quarantine list`. Expect `copy.txt` with an ID.
6. Create a new file in its place: `Set-Content "$t\copy.txt" "new"`. Then run
   `cargo run -p oopsback-cli -- quarantine restore <ID>`. Expect a refusal, and
   `copy.txt` still says "new".
7. Delete that new `copy.txt` yourself, and restore again. Expect "Restored".
8. `Get-Content "$t\copy.txt"` shows "OopsBack test", and
   `Get-Content "$t\copy.txt" -Stream hidden` shows "hidden text".
9. Delete the `OopsBackQuarantineTest` folder yourself.

## Quarantine on a USB stick (SR-023)

Use a stick with nothing important on it. If you can, test both FAT32 or exFAT, and
NTFS. FAT32 and exFAT have no hidden data, so leave that part out there.

1. Do the test above with `$t` set to a folder on the stick, such as `E:\Test`.
2. Expect the same results. The quarantine is now `E:\.oopsback-quarantine`.
3. After step 4, take the stick out safely and run `quarantine list`. Expect no error.
   Put it back in, and expect the file in the list again.
