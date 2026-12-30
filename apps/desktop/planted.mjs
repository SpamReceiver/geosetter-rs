// Temporary: a harmless finding that must stop this pull request.
const socket = new WebSocket('ws://127.0.0.1:1');
const waiting = new Map();
socket.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  waiting.get(m.id)?.(m);
};
