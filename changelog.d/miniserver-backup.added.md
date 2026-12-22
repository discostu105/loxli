- **`loxli backup create`** reads the files on the Miniserver's SD card over FTP into one ZIP: the program, changes made
  in the app, certificates, statistics, logs. It changes nothing on the Miniserver
  - `loxli backup verify` checks every file, `ls` lists and `extract` unpacks them
  - Putting files other than the program back is not tested, and there is no command for it
