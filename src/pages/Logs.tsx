import { useCallback, useEffect, useMemo, useState } from "react";
import { Button } from "../components/Button";
import { SearchBox, Tabs } from "../components/Field";
import { Chip, Empty, Panel } from "../components/Panel";
import { errorMessage, formatBytes, formatDateTime } from "../lib/format";
import { api } from "../lib/ipc";
import { useStore } from "../state/store";
import type { Diagnosis, LogFile } from "../lib/types";

export function LogsPage() {
  const { t, liveLog, notify } = useStore();
  const [tab, setTab] = useState<"live" | "files">("live");
  const [files, setFiles] = useState<LogFile[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [contents, setContents] = useState("");
  const [query, setQuery] = useState("");
  const [diagnoses, setDiagnoses] = useState<Diagnosis[]>([]);

  const reloadFiles = useCallback(async () => {
    try {
      setFiles(await api.listLogs());
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }, [notify]);

  useEffect(() => {
    void reloadFiles();
  }, [reloadFiles]);

  const openFile = useCallback(
    async (name: string) => {
      try {
        const text = await api.readLog(name);
        setSelected(name);
        setContents(text);
        setDiagnoses([]);
      } catch (cause) {
        notify(errorMessage(cause), "error");
      }
    },
    [notify],
  );

  const activeText = tab === "live" ? liveLog.join("\n") : contents;

  const filtered = useMemo(() => {
    const lines = activeText.split("\n");
    if (!query.trim()) return lines;
    const needle = query.trim().toLowerCase();
    return lines.filter((line) => line.toLowerCase().includes(needle));
  }, [activeText, query]);

  async function analyze() {
    try {
      const result = await api.analyzeText(activeText);
      setDiagnoses(result);
      if (result.length === 0) notify(t("logs.noDiagnosis"));
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function exportLog() {
    try {
      const name = selected ?? `console-${Date.now()}.log`;
      const path = await api.exportLog(name, activeText);
      notify(path, "success");
      await reloadFiles();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(activeText);
      notify(t("common.copied"), "success");
    } catch {
      notify(t("common.copy"), "error");
    }
  }

  return (
    <div className="page">
      <div className="page__head">
        <div>
          <div className="eyebrow">{t("nav.logs")}</div>
          <h1 className="page__title">{t("logs.title")}</h1>
          <div className="page__subtitle">{t("logs.subtitle")}</div>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <Button variant="ghost" icon="folder" onClick={() => void api.openPath("logs")}>
            {t("logs.openFolder")}
          </Button>
          <Button variant="ghost" icon="refresh" onClick={() => void reloadFiles()}>
            {t("common.refresh")}
          </Button>
        </div>
      </div>

      <div className="toolbar">
        <Tabs
          value={tab}
          onChange={setTab}
          items={[
            { value: "live", label: t("logs.live") },
            { value: "files", label: t("logs.files") },
          ]}
        />
        <div className="toolbar__spacer" />
        <SearchBox value={query} onChange={setQuery} placeholder={t("logs.filter")} />
        <Button variant="ghost" onClick={() => void copy()}>
          {t("common.copy")}
        </Button>
        <Button variant="ghost" onClick={() => void exportLog()}>
          {t("logs.export")}
        </Button>
        <Button variant="primary" icon="sparkle" onClick={() => void analyze()}>
          {t("logs.analyze")}
        </Button>
      </div>

      {tab === "files" && (
        <div className="list" style={{ marginBottom: 16 }}>
          {files.length === 0 ? (
            <Empty title={t("logs.empty")} />
          ) : (
            files.slice(0, 12).map((file) => (
              <button
                key={file.name}
                type="button"
                className={`row${selected === file.name ? " row--active" : ""}`}
                style={{ textAlign: "left", width: "100%" }}
                onClick={() => void openFile(file.name)}
              >
                <div className="row__body">
                  <div className="row__title">{file.name}</div>
                  <div className="row__meta">
                    {formatBytes(file.size)} · {formatDateTime(file.modifiedAt)}
                  </div>
                </div>
              </button>
            ))
          )}
        </div>
      )}

      <Panel pad={false} style={{ padding: 10 }}>
        <div className="log-view">
          {filtered.length === 0 || (filtered.length === 1 && filtered[0] === "") ? (
            <span style={{ color: "var(--silver-600)" }}>
              {tab === "live" ? t("home.noLog") : t("logs.empty")}
            </span>
          ) : (
            filtered.slice(-1200).map((line, index) => {
              const lower = line.toLowerCase();
              const severity = lower.includes("error") || lower.includes("exception")
                ? "error"
                : lower.includes("warn")
                  ? "warn"
                  : "info";
              return (
                <div key={index} className={severity}>
                  {line}
                </div>
              );
            })
          )}
        </div>
      </Panel>

      {diagnoses.length > 0 && (
        <div style={{ marginTop: 16, display: "flex", flexDirection: "column", gap: 10 }}>
          {diagnoses.map((diagnosis) => (
            <div key={diagnosis.rule} className="diag">
              <div className="diag__title">
                {diagnosis.title}
                <Chip tone={diagnosis.severity === "critical" ? "hot" : "muted"}>
                  {diagnosis.severity}
                </Chip>
                <Chip tone="muted">
                  {t(`logs.confidence.${diagnosis.confidence}`)} · {diagnosis.matches}×
                </Chip>
              </div>
              <div className="diag__block">
                <span className="diag__label">{t("logs.whatHappened")}</span>
                {diagnosis.whatHappened}
              </div>
              <div className="diag__block">
                <span className="diag__label">{t("logs.likelyCause")}</span>
                {diagnosis.likelyCause}
              </div>
              <div className="diag__block">
                <span className="diag__label">{t("logs.whatToCheck")}</span>
                <ul>
                  {diagnosis.checks.map((entry) => (
                    <li key={entry}>{entry}</li>
                  ))}
                </ul>
              </div>
              <div className="diag__block">
                <span className="diag__label">{t("logs.howToFix")}</span>
                <ul>
                  {diagnosis.fixes.map((entry) => (
                    <li key={entry}>{entry}</li>
                  ))}
                </ul>
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
