import {
  type ExtensionContext,
  ShellExecution,
  Task,
  TaskScope,
  Uri,
  commands,
  env,
  tasks,
  window,
  workspace,
} from 'vscode';
import { LanguageClient } from 'vscode-languageclient/node';

const INSTALL = 'https://terror.github.io/fy/docs/start/install/';

let client: LanguageClient | undefined;

const lints = () => workspace.getConfiguration('fy').get('lints', {});

const path = () => workspace.getConfiguration('fy').get('path', 'fy');

async function run() {
  const document = window.activeTextEditor?.document;

  if (document?.languageId !== 'fy') return;

  if (!(await document.save())) return;

  const task = new Task(
    { type: 'fy' },
    TaskScope.Workspace,
    'run',
    'fy',
    new ShellExecution(path(), [document.fileName])
  );

  task.presentationOptions = { clear: true };

  await tasks.executeTask(task);
}

async function start() {
  client = new LanguageClient(
    'fy',
    'fy',
    { args: ['server'], command: path() },
    {
      documentSelector: [{ language: 'fy' }],
      initializationOptions: { lints: lints() },
    }
  );

  try {
    await client.start();
  } catch {
    client = undefined;

    const choice = await window.showErrorMessage(
      `Couldn't start \`${path()} server\`. Install fy, or set \`fy.path\` to where it is.`,
      'Install fy'
    );

    if (choice) await env.openExternal(Uri.parse(INSTALL));
  }
}

async function stop() {
  const running = client;

  client = undefined;

  await running?.stop();
}

export async function activate({ subscriptions }: ExtensionContext) {
  const restart = async () => {
    await stop();
    await start();
  };

  subscriptions.push(
    commands.registerCommand('fy.restart', restart),
    commands.registerCommand('fy.run', run),
    workspace.onDidChangeConfiguration(async (event) => {
      if (
        event.affectsConfiguration('fy.lints') ||
        event.affectsConfiguration('fy.path')
      )
        await restart();
    })
  );

  await start();
}

export const deactivate = stop;
