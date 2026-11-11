# Dev-only fake TouchDesigner. Sample files are generated at build time so no binaries
# live in the repo: an image (PNG), an H.264 MP4, and a non-previewable gzip archive.
FROM alpine:3.22 AS samples
RUN apk add --no-cache ffmpeg
WORKDIR /samples
RUN ffmpeg -loglevel error -f lavfi -i testsrc2=size=1080x1080 -frames:v 1 portrait.png \
 && ffmpeg -loglevel error -f lavfi -i testsrc=duration=4:size=1280x720:rate=25 \
      -f lavfi -i sine=frequency=440:duration=4 \
      -c:v libx264 -profile:v high -pix_fmt yuv420p -c:a aac -shortest -movflags +faststart clip.mp4 \
 && mkdir /tmp/render-data && echo "fake TouchDesigner render data" > /tmp/render-data/notes.txt \
 && tar czf render-data.tar.gz -C /tmp render-data

FROM node:22.23.3-alpine
WORKDIR /app
COPY package.json server.mjs ./
COPY --from=samples /samples /samples
ENV PORT=9980 SAMPLES_DIR=/samples
EXPOSE 9980
USER node
CMD ["node", "server.mjs"]
