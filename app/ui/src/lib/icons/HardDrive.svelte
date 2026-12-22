<!-- Phosphor « hard-drive », plein (licence MIT) -->
<script lang="ts">
  let { size = 24, strokeWidth: _, fill: _f, ...rest }: { size?: number | string; [k: string]: unknown } = $props();
</script>

<svg xmlns="http://www.w3.org/2000/svg" width={size} height={size} viewBox="0 0 256 256" fill="currentColor" aria-hidden="true" {...rest}><path d="M224,64H32A16,16,0,0,0,16,80v96a16,16,0,0,0,16,16H224a16,16,0,0,0,16-16V80A16,16,0,0,0,224,64Zm-36,76a12,12,0,1,1,12-12A12,12,0,0,1,188,140Z"/></svg>
