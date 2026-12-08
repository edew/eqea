/* sv_snapshot.c as built for the oracle, its static functions callable */
#include "server/sv_snapshot.c"

void ref_w_SV_EmitPacketEntities( clientSnapshot_t *from, clientSnapshot_t *to, msg_t *msg ) {
	SV_EmitPacketEntities( from, to, msg );
}
void ref_w_SV_WriteSnapshotToClient( client_t *client, msg_t *msg ) { SV_WriteSnapshotToClient( client, msg ); }
void ref_w_SV_BuildClientSnapshot( client_t *client ) { SV_BuildClientSnapshot( client ); }
int ref_w_SV_RateMsec( client_t *client, int messageSize ) { return SV_RateMsec( client, messageSize ); }
