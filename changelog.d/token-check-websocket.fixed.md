- **`loxli token check`** no longer reports a working token as not valid, and no longer leaves an
  authentication error in the Miniserver's log with every call. **`loxli token refresh`** and
  **`loxli token revoke`** are sent the same way now; a refresh stores the new token the Miniserver answers with.
