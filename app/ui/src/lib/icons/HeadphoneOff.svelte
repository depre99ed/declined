<!-- Phosphor « headphones », plein (licence MIT), barré par nos soins : le jeu n'a pas cette variante. -->
<script lang="ts">
  let { size = 24, strokeWidth: _, fill: _f, ...rest }: { size?: number | string; [k: string]: unknown } = $props();
  const id = $props.id();
</script>

<svg xmlns="http://www.w3.org/2000/svg" width={size} height={size} viewBox="0 0 256 256" fill="currentColor" aria-hidden="true" {...rest}>
  <mask id="barre-{id}"><rect width="256" height="256" fill="#fff" /><path d="M66 32 226 208" stroke="#000" stroke-width="18" /></mask>
  <g mask="url(#barre-{id})"><path d="M232,128v56a24,24,0,0,1-24,24H192a24,24,0,0,1-24-24V144a24,24,0,0,1,24-24h23.65a87.71,87.71,0,0,0-87-80H128a88,88,0,0,0-87.64,80H64a24,24,0,0,1,24,24v40a24,24,0,0,1-24,24H48a24,24,0,0,1-24-24V128A104.11,104.11,0,0,1,201.89,54.66,103.41,103.41,0,0,1,232,128Z"/></g>
  <path d="M48 40 208 216" stroke="currentColor" stroke-width="16" stroke-linecap="round" />
</svg>
