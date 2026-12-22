<!-- Forme de statut façon Discord, dessinée dans une boîte carrée (x, y, d). Utilisable dans un <svg>. -->
<script lang="ts">
  import type { Status } from "../../api/types";
  let { status, x = 0, y = 0, d = 10 }: { status: Status; x?: number; y?: number; d?: number } = $props();
  const uid = $props.id();
  const r = $derived(d / 2);
  const color = $derived(
    status === "online" ? "var(--status-online)" : status === "idle" ? "var(--status-idle)" : status === "dnd" ? "var(--status-dnd)" : "var(--status-offline)",
  );
</script>

<defs>
  <mask id="st-{uid}" maskContentUnits="userSpaceOnUse">
    <rect {x} {y} width={d} height={d} fill="white" />
    {#if status === "idle"}
      <circle cx={x + d * 0.25} cy={y + d * 0.25} r={d * 0.375} fill="black" />
    {:else if status === "dnd"}
      <rect x={x + d * 0.1875} y={y + d * 0.375} width={d * 0.625} height={d * 0.25} rx={d * 0.125} fill="black" />
    {:else if status === "offline" || status === "invisible"}
      <circle cx={x + r} cy={y + r} r={d * 0.25} fill="black" />
    {/if}
  </mask>
</defs>
<circle cx={x + r} cy={y + r} {r} fill={color} mask="url(#st-{uid})" />
