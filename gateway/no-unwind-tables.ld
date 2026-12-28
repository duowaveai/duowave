/* The station's program without its unwinding tables (gateway/build.rs, `without_unwind_tables`). */
SECTIONS { /DISCARD/ : { *(.eh_frame .eh_frame.* .rela.eh_frame .eh_frame_hdr) } }
INSERT AFTER .text;
