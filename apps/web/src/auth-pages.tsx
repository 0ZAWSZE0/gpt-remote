import { useEffect, useState, type FormEvent } from "react";
import { useNavigate, useSearch } from "@tanstack/react-router";
import { KeyRound, LoaderCircle, LockKeyhole, ShieldCheck } from "lucide-react";
import { useAuth } from "./auth-context";

function Brand() {
  return (
    <div className="brand-lockup">
      <div className="brand-mark" aria-hidden="true">
        <span>›_</span>
      </div>
      <div>
        <strong>GPT Remote</strong>
        <span>Codex, on your own network</span>
      </div>
    </div>
  );
}

export function SetupPage() {
  const { token } = useSearch({ from: "/setup" });
  const { setupStatus, setup, loading } = useAuth();
  const navigate = useNavigate();
  const [password, setPassword] = useState("");
  const [confirmation, setConfirmation] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!loading && setupStatus?.configured) {
      void navigate({ to: "/login", replace: true });
    }
  }, [loading, navigate, setupStatus?.configured]);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (!token) {
      setError("This setup link is missing its one-time token.");
      return;
    }
    if (password.length < 8) {
      setError("Use at least 8 characters.");
      return;
    }
    if (password !== confirmation) {
      setError("Passwords do not match.");
      return;
    }
    setSubmitting(true);
    setError(null);
    try {
      await setup(token, password);
      await navigate({ to: "/", replace: true });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Setup failed");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <main className="auth-page">
      <section className="auth-card">
        <Brand />
        <div className="auth-heading">
          <span className="eyebrow">First-run setup</span>
          <h1>Set the owner password</h1>
          <p>This password unlocks the Gateway from devices on your local network. It is stored only as an Argon2id hash.</p>
        </div>
        {!token ? (
          <div className="callout warning">
            <ShieldCheck size={18} />
            <span>Open the one-time setup URL printed by the Gateway or shown by the Host Agent.</span>
          </div>
        ) : null}
        <form onSubmit={handleSubmit} className="auth-form">
          <input
            className="visually-hidden"
            type="text"
            name="username"
            autoComplete="username"
            value="owner"
            readOnly
            tabIndex={-1}
            aria-label="Owner"
          />
          <label className="field">
            <span>Password</span>
            <div className="input-shell">
              <LockKeyhole size={17} />
              <input
                type="password"
                autoComplete="new-password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
                placeholder="At least 8 characters"
              />
            </div>
          </label>
          <label className="field">
            <span>Confirm password</span>
            <div className="input-shell">
              <KeyRound size={17} />
              <input
                type="password"
                autoComplete="new-password"
                value={confirmation}
                onChange={(event) => setConfirmation(event.target.value)}
                placeholder="Repeat password"
              />
            </div>
          </label>
          {error ? <div className="form-error">{error}</div> : null}
          <button className="button primary wide" type="submit" disabled={submitting || !token}>
            {submitting ? <LoaderCircle className="spin" size={18} /> : null}
            Create Gateway
          </button>
        </form>
      </section>
    </main>
  );
}

export function LoginPage() {
  const { me, setupStatus, login, loading } = useAuth();
  const navigate = useNavigate();
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!loading && me) void navigate({ to: "/", replace: true });
  }, [loading, me, navigate]);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    try {
      await login(password);
      await navigate({ to: "/", replace: true });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Login failed");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <main className="auth-page">
      <section className="auth-card">
        <Brand />
        <div className="auth-heading">
          <span className="eyebrow">Owner access</span>
          <h1>Welcome back</h1>
          <p>Sign in to reach the Codex Hosts running on this network.</p>
        </div>
        {!loading && setupStatus && !setupStatus.configured ? (
          <div className="callout warning">
            <ShieldCheck size={18} />
            <span>The Gateway has not been configured. Open it from the Host machine using the one-time setup URL.</span>
          </div>
        ) : null}
        <form onSubmit={handleSubmit} className="auth-form">
          <input
            className="visually-hidden"
            type="text"
            name="username"
            autoComplete="username"
            value="owner"
            readOnly
            tabIndex={-1}
            aria-label="Owner"
          />
          <label className="field">
            <span>Password</span>
            <div className="input-shell">
              <LockKeyhole size={17} />
              <input
                type="password"
                autoComplete="current-password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
                placeholder="Owner password"
                autoFocus
              />
            </div>
          </label>
          {error ? <div className="form-error">{error}</div> : null}
          <button className="button primary wide" type="submit" disabled={submitting || !setupStatus?.configured}>
            {submitting ? <LoaderCircle className="spin" size={18} /> : null}
            Sign in
          </button>
        </form>
      </section>
    </main>
  );
}
