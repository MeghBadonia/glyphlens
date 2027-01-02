// Stands in for Ollama in the build tests: always gives the same answer.
const fs = require('fs');
let bad = false, solved = 0;
require('http').createServer((req, res) => {
  let input = '';
  req.on('data', d => input += d);
  req.on('end', () => {
    if (req.url === '/api/tags') return res.end(JSON.stringify({ models: [{ name: 'gemma4:12b-it-qat', capabilities: ['completion', 'vision', 'thinking'] }] }));
    const q = JSON.parse(input), [rules, user] = q.messages;
    const read = rules.content.includes('Copy the question');
    const ok = req.url === '/api/chat' && q.model === 'gemma4:12b-it-qat' && q.think === false && q.messages.length === 2 && (read || rules.content.includes('CONFIDENCE:')) && user.images[0].length > 100;
    bad = bad || !ok;
    const r = read ? 'QUESTION: Did everything arrive?\nOPTIONS: A) Pictures B) Nothing C) Rules D) Options'
      : `QUESTION: Did the picture, rules and options all arrive?\nCHOICE: ${ok ? 'A, C, D' : 'B'}\nANSWER: ${ok ? 'Yes, everything arrived' : 'No'}\nWHY: Test answer on ${process.platform} ${process.arch}.\nCODE: -\nCONFIDENCE: high`;
    solved += !read;
    // Two attempts that agree settle the vote.
    if (bad || solved === 2) fs.writeFileSync(process.env.GLYPHLENS_TEST_LOG, bad ? `bad: ${req.url} ${q.model} think=${q.think} pictures=${user.images.length}` : 'ok');
    for (const content of r.split(/(?<=\n)/)) res.write(JSON.stringify({ message: { role: 'assistant', content }, done: false }) + '\n');
    res.end(JSON.stringify({ message: { role: 'assistant', content: '' }, done: true, done_reason: 'stop' }) + '\n');
  });
}).listen(11434, '127.0.0.1');
