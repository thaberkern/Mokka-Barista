FROM python:3.12-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends curl libgomp1 \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 1000 mokka \
    && useradd --uid 1000 --gid 1000 --home-dir /var/lib/mokkabarista --shell /sbin/nologin mokka \
    && mkdir -p /var/lib/mokkabarista/vision \
    && chown -R mokka:mokka /var/lib/mokkabarista

WORKDIR /app
COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt
COPY app.py .

USER mokka
EXPOSE 8083
ENTRYPOINT ["python", "app.py"]
