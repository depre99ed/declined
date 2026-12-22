<script lang="ts">
  let { title, text }: { title: string; text?: string } = $props();
</script>

<div class="head">
  <h1>{title}</h1>
  {#if text}<p>{text}</p>{/if}
</div>

<style>
  .head {
    margin-bottom: 32px;
  }
  h1 {
    font-size: var(--fs-20);
    font-weight: 600;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-normal);
  }
  p {
    margin-top: 8px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-normal);
  }
</style>
