<!-- Phosphor « monitor », plein (licence MIT) -->
<script lang="ts">
  let { size = 24, strokeWidth: _, fill: _f, ...rest }: { size?: number | string; [k: string]: unknown } = $props();
</script>

<svg xmlns="http://www.w3.org/2000/svg" width={size} height={size} viewBox="0 0 256 256" fill="currentColor" aria-hidden="true" {...rest}><path d="M232,64V176a24,24,0,0,1-24,24H48a24,24,0,0,1-24-24V64A24,24,0,0,1,48,40H208A24,24,0,0,1,232,64ZM160,216H96a8,8,0,0,0,0,16h64a8,8,0,0,0,0-16Z"/></svg>
