# `bddkit_abi_version`

Returns the ABI generation the plugin was built for (3 to 8; a plugin that should load on older hosts reports an older number). It is the one call made before the version is known, so neither side can check it against the other: export it with exactly this signature.
