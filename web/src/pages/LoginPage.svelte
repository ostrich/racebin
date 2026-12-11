<script lang="ts">
  import { recoveryPath } from "../app/pasteDraft";
  import { showNotice } from "../app/notices";
  import { navigate } from "../navigation";
  import { signIn, authenticationState } from "../app/session";

  let submitting = $derived($authenticationState.phase === "authenticating");

  async function submit(event: SubmitEvent): Promise<void> {
    const data = new FormData(event.currentTarget as HTMLFormElement);
    if (submitting) return;
    try {
      const session = await signIn({
        username: String(data.get("username") ?? ""),
        password: String(data.get("password") ?? ""),
        remember: data.has("remember")
      });
      if (!session) return;
      await navigate(recoveryPath(session.user?.id) ?? "/pastes");
    } catch (error) {
      showNotice(error instanceof Error ? error.message : "Login failed", "error");
    }
  }
</script>

<section class="auth">
  <form
    onsubmit={(event) => {
      event.preventDefault();
      void submit(event);
    }}
  >
    <h1>Log in</h1>
    <label class="field"
      ><span>Username</span><input name="username" autocomplete="username" required /></label
    >
    <label class="field"
      ><span>Password</span><input
        type="password"
        name="password"
        autocomplete="current-password"
        required
      /></label
    >
    <label class="check"
      ><input type="checkbox" name="remember" /><span>Keep me signed in</span></label
    >
    <button class="button primary" type="submit" disabled={submitting}
      >{submitting ? "Logging in…" : "Log in"}</button
    >
  </form>
</section>
