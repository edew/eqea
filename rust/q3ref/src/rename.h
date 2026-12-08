/* The C reference's exported names, prefixed so they don't clash with the
   Rust ports linked into the same test binary. */
#define Com_BlockChecksum ref_Com_BlockChecksum
#define Com_BlockChecksumKey ref_Com_BlockChecksumKey
#define MD4Init ref_MD4Init
#define MD4Update ref_MD4Update
#define MD4Final ref_MD4Final
#define Huff_Compress ref_Huff_Compress
#define Huff_Decompress ref_Huff_Decompress
#define Huff_Init ref_Huff_Init
#define Huff_addRef ref_Huff_addRef
#define Huff_Receive ref_Huff_Receive
#define Huff_transmit ref_Huff_transmit
#define Huff_offsetReceive ref_Huff_offsetReceive
#define Huff_offsetTransmit ref_Huff_offsetTransmit
#define Huff_putBit ref_Huff_putBit
#define Huff_getBit ref_Huff_getBit
#define Com_Memset ref_Com_Memset
#define Com_Memcpy ref_Com_Memcpy
