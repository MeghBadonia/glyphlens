// Stands in for Ollama in the build tests: always gives the same answer.
const fs = require('fs');
require('http').createServer((req, res) => {
  let input = '';
  req.on('data', d => input += d);
  req.on('end', () => {
    if (req.url === '/api/tags') return res.end(JSON.stringify({ models: [{ name: 'gemma4:e4b', capabilities: ['completion', 'vision', 'thinking'] }] }));
    const q = JSON.parse(input), [rules, user] = q.messages;
    const ok = req.url === '/api/chat' && q.model === 'gemma4:e4b' && q.think === false && rules.content.includes('NO_CHANGE') && user.images[0].length > 100;
    const r = `QUESTION: Did the picture, rules and options all arrive?\nCHOICE: ${ok ? 'A, C, D' : 'B'}\nANSWER: ${ok ? 'Yes, everything arrived' : 'No'}\nWHY: Test answer on ${process.platform} ${process.arch}.\nCODE: -\nCONFIDENCE: high`;
    fs.writeFileSync(process.env.GLYPHLENS_TEST_LOG, ok ? 'ok' : `bad: ${req.url} ${q.model} think=${q.think} pictures=${user.images.length}`);
    for (const content of r.split(/(?<=\n)/)) res.write(JSON.stringify({ message: { role: 'assistant', content }, done: false }) + '\n');
    res.end(JSON.stringify({ message: { role: 'assistant', content: '' }, done: true, done_reason: 'stop' }) + '\n');
  });
}).listen(11434, '127.0.0.1');
