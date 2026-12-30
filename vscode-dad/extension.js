const vscode = require('vscode');
const path = require('path');
const fs = require('fs');

const TERMINAL_NAME = 'الضاد';

function binaryPath(context) {
    const exe = process.platform === 'win32' ? 'dad.exe' : 'dad';
    return path.join(context.extensionPath, 'bin', `${process.platform}-${process.arch}`, exe);
}

function ensureBinary(context) {
    const bin = binaryPath(context);
    if (fs.existsSync(bin)) {
        if (process.platform !== 'win32') {
            try { fs.chmodSync(bin, 0o755); } catch (e) { /* read-only install */ }
        }
        return bin;
    }
    vscode.window.showErrorMessage(
        `مترجم الضاد مش موجود لنظامك (${process.platform}-${process.arch}). حمّله من ريبو المشروع.`,
        'افتح الريبو'
    ).then((pick) => {
        if (pick) vscode.env.openExternal(vscode.Uri.parse('https://github.com/Krank-Void/dad-lang/releases'));
    });
    return null;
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

function quote(p) {
    return `"${p}"`;
}

function terminal() {
    const existing = vscode.window.terminals.find((t) => t.name === TERMINAL_NAME);
    const term = existing || vscode.window.createTerminal(TERMINAL_NAME);
    term.show(true);
    return term;
}

async function runFile(context) {
    const editor = activeDadFile();
    if (!editor) return;
    if (editor.document.isDirty) await editor.document.save();
    const bin = ensureBinary(context);
    if (!bin) return;
    terminal().sendText(`${quote(bin)} ${quote(editor.document.uri.fsPath)}`);
}

async function buildFile(context) {
    const editor = activeDadFile();
    if (!editor) return;
    if (editor.document.isDirty) await editor.document.save();
    const bin = ensureBinary(context);
    if (!bin) return;
    const src = editor.document.uri.fsPath;
    const out = path.join(
        path.dirname(src),
        path.basename(src, path.extname(src)) + (process.platform === 'win32' ? '.exe' : '')
    );
    terminal().sendText(`${quote(bin)} build ${quote(src)} -o ${quote(out)}`);
}

function activate(context) {
    context.subscriptions.push(
        vscode.commands.registerCommand('dad.run', () => runFile(context)),
        vscode.commands.registerCommand('dad.build', () => buildFile(context))
    );
}

function deactivate() {}

module.exports = { activate, deactivate };
