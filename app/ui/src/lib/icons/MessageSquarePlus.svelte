<!-- Phosphor « chat-circle », plein (licence MIT), avec un « + » ajouté par nos soins. -->
<script lang="ts">
  let { size = 24, strokeWidth: _, fill: _f, ...rest }: { size?: number | string; [k: string]: unknown } = $props();
  const id = $props.id();
</script>

<svg xmlns="http://www.w3.org/2000/svg" width={size} height={size} viewBox="0 0 256 256" fill="currentColor" aria-hidden="true" {...rest}>
  <mask id="coin-{id}"><rect width="256" height="256" fill="#fff" /><circle cx="198" cy="198" r="56" fill="#000" /></mask>
  <g mask="url(#coin-{id})"><path d="M232,128A104,104,0,0,1,79.12,219.82L45.07,231.17a16,16,0,0,1-20.24-20.24l11.35-34.05A104,104,0,1,1,232,128Z"/></g>
  <path d="M198 158v80M158 198h80" stroke="currentColor" stroke-width="22" stroke-linecap="round" />
</svg>
