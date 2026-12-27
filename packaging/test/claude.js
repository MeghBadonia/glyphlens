// Stands in for Claude Code in the build tests: always gives the same answer.
const fs = require('fs');
const a = process.argv, rules = fs.readFileSync(a[a.indexOf('--system-prompt-file') + 1], 'utf8');
let input = '';
process.stdin.on('data', d => input += d);
process.stdin.on('end', () => {
  const c = JSON.parse(input).message.content;
  const ok = rules.includes('NO_CHANGE') && a.includes('--strict-mcp-config') && a[a.indexOf('--tools') + 1] === '' && c[0].source.data.length > 100;
  const r = `QUESTION: Did the picture, rules and options all arrive?\nCHOICE: ${ok ? 'A, C, D' : 'B'}\nANSWER: ${ok ? 'Yes, everything arrived' : 'No'}\nWHY: Test answer on ${process.platform} ${process.arch}.\nCODE: -\nCONFIDENCE: high`;
  fs.writeFileSync(process.env.GLYPHLENS_TEST_LOG, ok ? 'ok' : 'bad: ' + JSON.stringify(a.slice(2)));
  console.log(JSON.stringify({ type: 'result', is_error: false, result: r }));
});
