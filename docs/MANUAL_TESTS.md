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
7. Delete the `OopsBackTest` folder yourself in File Explorer.

If a cloud icon changes to a green tick because of a scan, the test failed. Stop
using `dupes` on OneDrive folders until it is fixed.
