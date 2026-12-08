/* sv_world.c as built for the oracle, with its layout and statics exposed */
#include "server/sv_world.c"

const size_t ref_w_worldSector_layout[] = {
	sizeof( worldSector_t ), offsetof( worldSector_t, axis ), offsetof( worldSector_t, dist ),
	offsetof( worldSector_t, children ), offsetof( worldSector_t, entities )
};
