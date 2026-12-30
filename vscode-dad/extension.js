const vscode = require('vscode');
const path = require('path');
const fs = require('fs');

function binaryPath(context) {
    const exe = process.platform === 'win32' ? 'dad.exe' : 'dad';
    return path.join(context.extensionPath, 'bin', `${process.platform}-${process.arch}`, exe);
}

function ensureBinary(context) {
    const bin = binaryPath(context);
    if (!fs.existsSync(bin)) {
        vscode.window.showErrorMessage(
            `مترجم الضاد مش موجود لنظامك (${process.platform}-${process.arch}).`,
            'افتح صفحة الإصدارات'
        ).then((pick) => {
            if (pick) vscode.env.openExternal(vscode.Uri.parse('https://github.com/Krank-Void/dad-lang/releases'));
        });
        return null;
    }
    if (process.platform !== 'win32') {
        try { fs.chmodSync(bin, 0o755); } catch (e) { }
    }
    return bin;
}

function activeDadFile() {
    const editor = vscode.window.activeTextEditor;
    if (!editor) {
        vscode.window.showWarningMessage('افتح ملف .dad الأول.');
        return null;
    }
    if (editor.document.languageId !== 'dad') {
        vscode.window.showWarningMessage('الملف الحالي مش ملف ضاد.');
        return null;
    }
    return editor;
}

function outputPath(src) {
    const ext = process.platform === 'win32' ? '.exe' : '';
    return path.join(path.dirname(src), path.basename(src, path.extname(src)) + ext);
}

async function runTask(context, args, name) {
    const bin = ensureBinary(context);
    if (!bin) return;
    const task = new vscode.Task(
        { type: 'dad', name },
        vscode.TaskScope.Workspace,
        name,
        'الضاد',
        new vscode.ProcessExecution(bin, args),
        []
    );
    task.presentationOptions = {
        reveal: vscode.TaskRevealKind.Always,
        panel: vscode.TaskPanelKind.Dedicated,
        clear: true,
        close: false,
        focus: true,
    };
    await vscode.tasks.executeTask(task);
}

async function runFile(context) {
    const editor = activeDadFile();
    if (!editor) return;
    if (editor.document.isDirty) await editor.document.save();
    const src = editor.document.uri.fsPath;
    await runTask(context, [src], `شغّل ${path.basename(src)}`);
}

async function buildFile(context) {
    const editor = activeDadFile();
    if (!editor) return;
    if (editor.document.isDirty) await editor.document.save();
    const src = editor.document.uri.fsPath;
    await runTask(context, ['build', src, '-o', outputPath(src)], `صدّر ${path.basename(src)}`);
}

function activate(context) {
    context.subscriptions.push(
        vscode.commands.registerCommand('dad.run', () => runFile(context)),
        vscode.commands.registerCommand('dad.build', () => buildFile(context))
    );
}

function deactivate() {}

module.exports = { activate, deactivate };
