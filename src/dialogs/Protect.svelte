<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { toast, dismissToast } from "../lib/state.svelte";
  import { fail, pickSavePath, suggestName, baseName } from "../lib/actions.svelte";

  let { tab, close }: { tab: DocTab; close: (v?: unknown) => void } = $props();
  let pw = $state("");
  let pw2 = $state("");
  let owner = $state("");
  let restrict = $state(false);
  let allowPrint = $state(true);
  let allowCopy = $state(false);
  let allowEdit = $state(false);
  let allowAnnot = $state(true);
  let allowForms = $state(true);
  let asCopy = $state(false);

  const mismatch = $derived(pw2.length > 0 && pw !== pw2);
  const ok = $derived(pw.length > 0 && pw === pw2 && pw.length <= 120 && (!restrict || owner.length > 0));

  async function go() {
    let dest: string | null = null;
    if (asCopy || !tab.path || tab.info.source_format) {
      dest = await pickSavePath(suggestName(tab, " (protected)"));
      if (!dest) return;
    }
    close("ok");
    const t = toast("progress", "Encrypting (AES-256)…");
    try {
      const s = await api.save(tab.id, {
        dest,
        protect: {
          user_password: pw,
          owner_password: restrict ? owner : pw,
          allow_print: !restrict || allowPrint,
          allow_copy: !restrict || allowCopy,
          allow_edit: !restrict || allowEdit,
          allow_annotate: !restrict || allowAnnot,
          allow_forms: !restrict || allowForms,
        },
      });
      tab.setInfo(s.info);
      tab.applyChange(s.change, s.info.sizes);
      tab.dirty = false;
      dismissToast(t);
      toast("success", `${baseName(s.result.path)} now needs a password to open.`);
    } catch (e) {
      dismissToast(t);
      fail(e);
    }
  }
</script>

<Modal title="Protect with a password" onclose={() => close(undefined)} width={480} testid="dialog-protect">
  <label class="field"><span>Password to open</span><input class="input" type="password" bind:value={pw} data-testid="protect-pw" /></label>
  <label class="field"><span>Confirm password</span><input class="input" type="password" bind:value={pw2} data-testid="protect-pw2" /></label>
  {#if mismatch}<p class="err">The passwords don't match.</p>{/if}
  <label class="check"><input type="checkbox" bind:checked={restrict} data-testid="protect-restrict" /> Restrict what others can do</label>
  {#if restrict}
    <div class="perm">
      <label class="field"><span>Permissions password (to change these limits)</span><input class="input" type="password" bind:value={owner} data-testid="protect-owner" /></label>
      <label class="check"><input type="checkbox" bind:checked={allowPrint} /> Allow printing</label>
      <label class="check"><input type="checkbox" bind:checked={allowCopy} data-testid="protect-copy" /> Allow copying text and images</label>
      <label class="check"><input type="checkbox" bind:checked={allowEdit} /> Allow editing and page changes</label>
      <label class="check"><input type="checkbox" bind:checked={allowAnnot} /> Allow comments</label>
      <label class="check"><input type="checkbox" bind:checked={allowForms} /> Allow filling forms</label>
    </div>
  {/if}
  <label class="check"><input type="checkbox" bind:checked={asCopy} /> Save as a new file (keep this one unprotected)</label>
  <p class="muted small m0">Encryption: AES-256. There is no way to recover a forgotten password.</p>
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" disabled={!ok} onclick={go} data-testid="protect-ok">Protect</button>
  {/snippet}
</Modal>

<style>
  .err {
    margin: 0;
    color: var(--danger);
  }
  .perm {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: var(--radius-l);
    background: var(--surface-2);
  }
  .m0 {
    margin: 0;
  }
</style>
