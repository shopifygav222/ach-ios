// Asks test/drive.py for what a finger cannot do: look at the server's log, take a picture, stop the server.
const answer = http.get('http://127.0.0.1:8090/' + DO)
if (!answer.ok) throw new Error(DO + ': ' + answer.body)
output.answer = answer.body
