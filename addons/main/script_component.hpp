// Shared constants for the Addon's functions. A macro, not a global: user Execs run in mission
// namespace and could overwrite a global.

// Max bytes per `callExtension` argument Chunk (Addon -> Extension). Measured in beta 08 (Arma 3 2.22, see
// .scratch/beta/issues/08-measure-chunk-limits.md): arguments up to 1 MB arrive intact, and a 64 KB argument
// costs about 0.24 ms on the game thread. The size is half the limit capped at 64 KB, so the cost of each
// call stays bounded. The other direction has its own size, MAX_CALLBACK_CHUNK in
// crates/glmcp-arma3-extension/src/chunks.rs.
#define GLMCP_MAX_ARG_CHUNK 65536

// Characters per argument Chunk: (bytes - 256 bytes of headroom for the other arguments) / 4, the worst-case
// UTF-8 width of one character (a doubled '"' is only 2).
#define GLMCP_ARG_CHUNK_CHARS (floor ((GLMCP_MAX_ARG_CHUNK - 256) / 4))
