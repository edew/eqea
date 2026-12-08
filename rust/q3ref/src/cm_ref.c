/* What the comparison tests read of cm_*.c's state. */
#include "../../code/qcommon/cm_local.h"

/* cm, the loaded clipMap_t */
clipMap_t *ref_cm_state( void ) {
	return &cm;
}

/* box_model, the temporary box and capsule's model */
extern cmodel_t box_model;

cmodel_t *ref_cm_box_model( void ) {
	return &box_model;
}
