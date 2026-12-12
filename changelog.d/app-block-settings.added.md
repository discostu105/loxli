- **Saving and `loxli config push` keep block settings changed in the app**, such as an Intercom's. They no longer
  stop the save with "Something changed outside loxli": loxli takes them over when the change is only in settings
  that the source does not write. Anything else still stops it.
