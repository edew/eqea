/* The C reference's exported names, prefixed so they don't clash with the
   Rust ports linked into the same test binary. */
#define Com_BlockChecksum ref_Com_BlockChecksum
#define Com_BlockChecksumKey ref_Com_BlockChecksumKey
#define MD4Init ref_MD4Init
#define MD4Update ref_MD4Update
#define MD4Final ref_MD4Final
#define Com_Memset ref_Com_Memset
#define Com_Memcpy ref_Com_Memcpy
