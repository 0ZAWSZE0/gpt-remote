import { useEffect, useState, type FormEvent } from "react";
import { useNavigate } from "@tanstack/react-router";
import { LockKeyhole, ShieldCheck } from "lucide-react";
import { useAuth } from "./auth-context";
import { BrandMark } from "./brand-mark";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardDescription,
  CardHeader,
  CardPanel,
  CardTitle,
} from "@/components/ui/card";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";

function Brand() {
  return (
    <div className="flex items-center gap-3">
      <BrandMark className="size-10 text-base" />
      <div className="flex flex-col leading-tight">
        <strong className="text-sm font-semibold">GPT Remote</strong>
        <span className="text-xs text-muted-foreground">
          在自己的网络中运行 Codex
        </span>
      </div>
    </div>
  );
}

function AuthLayout({ children }: { children: React.ReactNode }) {
  return (
    <main className="auth-page grid min-h-full place-items-center bg-muted/40 p-4">
      <section className="auth-card flex w-full max-w-md flex-col gap-6">
        <Brand />
        {children}
      </section>
    </main>
  );
}

export function SetupPage() {
  const { setupStatus, loading } = useAuth();
  const navigate = useNavigate();

  useEffect(() => {
    if (!loading && setupStatus?.configured) {
      void navigate({ to: "/login", replace: true });
    }
  }, [loading, navigate, setupStatus?.configured]);

  return (
    <AuthLayout>
      <Card>
        <CardHeader>
          <span className="text-xs font-medium text-muted-foreground">
            本机设置
          </span>
          <CardTitle render={<h1 />} className="text-xl">
            请在本机应用设置密码
          </CardTitle>
          <CardDescription>
            网页登录密码已移到 GPT Remote Operations 本机应用管理，WebUI
            不再提供密码设置表单。
          </CardDescription>
        </CardHeader>
        <CardPanel className="flex flex-col gap-4">
          <Alert variant="warning">
            <ShieldCheck />
            <AlertDescription>
              打开本机 <strong>GPT Remote Operations</strong>，进入
              <strong>服务 → 网页登录密码</strong> 完成首次设置或修改。
            </AlertDescription>
          </Alert>
          <p className="text-sm text-muted-foreground">
            设置完成后回到这里，即可使用新的网页登录密码登录。
          </p>
        </CardPanel>
      </Card>
    </AuthLayout>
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
      setError(cause instanceof Error ? cause.message : "登录失败");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <AuthLayout>
      <Card>
        <CardHeader>
          <span className="text-xs font-medium text-muted-foreground">
            所有者登录
          </span>
          <CardTitle render={<h1 />} className="text-xl">
            欢迎回来
          </CardTitle>
          <CardDescription>
            登录后即可访问此网络中运行的 Codex 主机。
          </CardDescription>
        </CardHeader>
        <CardPanel>
          <form
            onSubmit={handleSubmit}
            className="auth-form flex flex-col gap-4"
          >
            {!loading && setupStatus && !setupStatus.configured ? (
              <Alert variant="warning">
                <ShieldCheck />
                <AlertDescription>
                  网关还没有配置。请打开本机的 GPT Remote Operations， 进入“服务
                  → 网页登录密码”完成设置。
                </AlertDescription>
              </Alert>
            ) : null}
            <input
              className="sr-only"
              type="text"
              name="username"
              autoComplete="username"
              value="owner"
              readOnly
              tabIndex={-1}
              aria-label="所有者"
            />
            <Field>
              <FieldLabel>网页登录密码</FieldLabel>
              <div className="relative">
                <LockKeyhole className="pointer-events-none absolute top-1/2 left-3 z-10 size-4 -translate-y-1/2 text-muted-foreground" />
                <Input
                  className="[&_input]:ps-9"
                  type="password"
                  autoComplete="current-password"
                  value={password}
                  onChange={(event) => setPassword(event.target.value)}
                  placeholder="请输入网页登录密码"
                  autoFocus
                />
              </div>
            </Field>
            {error ? (
              <Alert variant="error" className="form-error">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <Button
              type="submit"
              className="w-full"
              loading={submitting}
              disabled={!setupStatus?.configured}
            >
              登录
            </Button>
          </form>
        </CardPanel>
      </Card>
    </AuthLayout>
  );
}
