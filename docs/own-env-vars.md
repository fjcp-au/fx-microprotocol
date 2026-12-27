# Own environment variables

Covers the config keys that replace settings once read from the environment, and the microspace paths for children.
Leaves the consumers' fallback and deprecation lines to the programs that read the keys.


## Config keys

- **`[toolbox.chrome] path`:** the Chrome program, replacing `FX_CHROME_PATH`
- **`[toolbox.web-search] engine`:** the engine's name, replacing `MICA_WEB_SEARCH_ENGINE`
- **`[toolbox.web-search] url`:** an `http://` or `https://` endpoint, replacing `MICA_WEB_SEARCH_URL`
- **User's files only:** each names a program or an endpoint, so a repo's file that sets one is an error naming the file
- **Merge:** the latest user file that sets a key wins
- **Code:** `chrome_config` and `web_search_config` in `microprotocol-sandbox`; both are checked at load by `check_tier`


## Microspace paths

- **No `set_var`:** `freeze_microspace` keeps the root and dot directory in the process and sets no variable
- **In-process readers** use `microspace_root()` and `microspace_dotdir()`, or `toolbox_config::environ()`, which carries the frozen pair
- **Children** get `MICA_MICROSPACE_ROOT` and `MICA_MICROSPACE_DOTDIR` from `microspace_env_pairs()`
- **`agent_env_pairs`** includes them, so miha's children have them
- **Never touched:** the path and identity variables, and the `$(name)/` forms in config
