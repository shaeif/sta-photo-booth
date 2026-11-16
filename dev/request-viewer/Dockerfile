# Dev-only request viewer (Compose profile "monitor"). Reads other containers' logs
# and MongoDB through the Docker socket, so it needs /var/run/docker.sock mounted.
FROM docker:29.1.4-cli
RUN apk add --no-cache python3
COPY server.py /app/server.py
EXPOSE 18900
ENTRYPOINT ["python3", "-u", "/app/server.py", "--bind", "0.0.0.0", "--port", "18900"]
