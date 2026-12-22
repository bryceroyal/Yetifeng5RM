/* AT32F421C8T7: 64K flash total, split by the stock KDH_Bootloader into
 * a 4K bootloader region (0x08000000-0x08001000, left untouched) and a
 * 60K application region starting at 0x080010000
 */
MEMORY
{
  FLASH : ORIGIN = 0x08001000, LENGTH = 60K
  RAM   : ORIGIN = 0x20000000, LENGTH = 16K
}

/* The selected theme's colours, after the app area so they never move it. */
SECTIONS
{
  .theme (NOLOAD) : ALIGN(4)
  {
    *(.theme .theme.*);
  } > RAM
} INSERT AFTER .uninit;

/* Apps are linked to run at 0x200001D0 (see each app's app.x): if the
 * firmware's own RAM grows or shrinks, the app area would move and every
 * installed app would crash. */
ASSERT(__suninit == 0x200001D0 || DEFINED(__diag), "app area moved from 0x200001D0: installed apps would crash");
