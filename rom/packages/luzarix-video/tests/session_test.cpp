// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Plays Android on one side of a session and the host on the other, over a socket pair. A static program, so it runs on
// any Linux.
#include <sys/socket.h>
#include <unistd.h>

#include <chrono>
#include <string>
#include <thread>

#include "../src/formats.h"
#include "../src/picture.h"
#include "played.h"

using namespace luzarix::video;

namespace {

void theHostNamesItsFormatsOrRefuses() {
    for (const uint16_t status : {0, 1}) {
        int ends[2];
        CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, ends) == 0);
        Host host(ends[1]);
        std::thread answering([&] { host.answer(status, "avc,vp9"); });
        std::string said;
        const bool opened = Link::greet(ends[0], 0, 0, 0, 2000, &said) != nullptr;
        answering.join();
        CHECK(opened == (status == 0) && said == (opened ? "avc,vp9" : ""));
    }
    int ends[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, ends) == 0);
    std::string said;
    CHECK(Link::greet(ends[0], 1, 0, 0, 50, &said) == nullptr);  // a host that says nothing
    close(ends[1]);
}

void onlyTheNamedFormatsAreOffered() {
    CHECK(offered("").empty() && offered("theora").empty());
    const auto found = offered("vp9,avc");
    CHECK(found.size() == 2 && found[0]->code == 3 && found[1]->code == 1);
}

void everyWorkIsAnswered() {
    Scene scene;
    scene.queue(1, kConfig);
    CHECK(scene.answers->next() == "1");
    for (uint64_t index = 2; index <= 4; ++index) scene.queue(index);
    uint64_t ids[3];
    CHECK(scene.host->next() == "1:1:u1");
    CHECK(scene.host->next(&ids[0]) == "1:0:u2" && scene.host->next(&ids[1]) == "1:0:u3");
    CHECK(scene.host->next(&ids[2]) == "1:0:u4" && ids[0] < ids[1] && ids[1] < ids[2]);
    scene.host->picture(ids[0]);
    scene.host->picture(ids[2]);  // shown before the one that came earlier
    scene.host->say(ToGuest::kNoPicture, ids[1]);
    CHECK(scene.answers->next() == "2+picture" && scene.answers->next() == "4+picture");
    CHECK(scene.answers->next() == "3");
    scene.queue(50);  // nothing in it, nothing to decode
    CHECK(scene.answers->next() == "50");
}

void theEndIsSaidAfterTheLastPicture() {
    Scene scene;
    scene.queue(1);
    scene.queue(2, kEnd);
    uint64_t first, last, drain;
    CHECK(scene.host->next(&first) == "1:0:u1" && scene.host->next(&last) == "1:0:u2");
    CHECK(scene.host->next(&drain) == "2:0:" && drain > last);
    scene.host->picture(last);
    scene.host->picture(first);
    scene.host->say(ToGuest::kDrained, drain);
    CHECK(scene.answers->next() == "2+picture-incomplete" && scene.answers->next() == "1+picture");
    CHECK(scene.answers->next() == "2-end");
    scene.queue(51, kEnd);  // the end as a work item of its own
    CHECK(scene.host->next(&drain) == "2:0:");
    scene.host->say(ToGuest::kDrained, drain);
    CHECK(scene.answers->next() == "51-end");
}

void aFlushTakesBackWhatIsNotAnswered() {
    Scene scene;
    scene.queue(1, kConfig);
    scene.queue(2);
    scene.queue(3);
    uint64_t second, third, fourth;
    CHECK(scene.host->next() == "1:1:u1");
    CHECK(scene.host->next(&second) == "1:0:u2" && scene.host->next(&third) == "1:0:u3");
    CHECK(scene.answers->next() == "1");
    std::list<std::unique_ptr<C2Work>> flushed;
    scene.session->flush(&flushed);
    CHECK(flushed.size() == 2 && flushed.front()->input.ordinal.frameIndex.peekull() == 2);
    scene.host->picture(second);  // was on its way
    scene.queue(4);
    CHECK(scene.host->next() == "3:0:" && scene.host->next() == "1:1:u1");  // the parameter sets again
    CHECK(scene.host->next(&fourth) == "1:0:u4" && fourth > third);
    scene.host->picture(third);
    scene.host->picture(fourth);
    CHECK(scene.answers->next() == "4+picture");
}

void aFlushEndsTheWaitForABuffer() {
    Scene scene;
    uint64_t id = 0;
    for (uint64_t index = 1; id < 'z' - 'a'; ++index) {  // the played picture with this id finds no buffer
        scene.queue(index % 50);
        scene.host->next(&id);
        if (id < 'z' - 'a') {
            scene.host->picture(id);
            scene.answers->next();
        }
    }
    scene.host->picture(id);
    CHECK(scene.answers->next() == "full");
    std::list<std::unique_ptr<C2Work>> flushed;
    scene.session->flush(&flushed);
    CHECK(flushed.size() == 1);
    scene.queue(7);
    CHECK(scene.host->next() == "3:0:" && scene.host->next(&id) == "1:0:u7");
    scene.host->say(ToGuest::kNoPicture, id);
    CHECK(scene.answers->next() == "7");
}

void aStopKeepsTheConnection() {
    Scene scene;
    uint64_t first, second;
    scene.queue(1);
    CHECK(scene.host->next(&first) == "1:0:u1");
    scene.session->stop();
    scene.host->picture(first);  // was on its way
    scene.queue(2);              // waits for the start
    const auto answers = std::make_shared<Answers>();
    scene.session->start(std::make_shared<Android>(answers));
    CHECK(scene.host->next() == "3:0:" && scene.host->next(&second) == "1:0:u2");
    scene.host->picture(second);
    CHECK(answers->next() == "2+picture" && !scene.session->broken());
    scene.host.reset();
    CHECK(answers->next() == "failed " + std::to_string(C2_CORRUPTED) && scene.session->broken());
    CHECK(scene.answers->told.empty());
}

void whatCannotGoOnIsAnError() {
    const std::string corrupted = "failed " + std::to_string(C2_CORRUPTED);
    {
        Scene scene;
        scene.host->say(ToGuest::kFailed, 0, 3);
    }  // ends while the host still owes the reason
    for (int kind = 0; kind < 4; ++kind) {
        Scene scene;
        uint64_t id = 0;
        scene.queue(kind == 3 ? 99 : 1);
        if (kind != 3) scene.host->next(&id);
        if (kind == 0) scene.host.reset();                     // the process is gone
        if (kind == 1) scene.host->picture(id, 4098, 2, 12);   // too large
        if (kind == 2) scene.host->picture(id, 4, 2, 13);      // more than its size
        CHECK(scene.answers->next() == corrupted);
    }
}

void picturesFitEveryLayout() {
    const uint8_t nv12[12] = {1, 2, 3, 4, 5, 6, 7, 8, 11, 21, 12, 22};
    for (const int colours : {1, 2, -2}) {  // planar; U first; V first
        uint8_t memory[64] = {};
        C2PlanarLayout layout = {};
        layout.planes[C2PlanarLayout::PLANE_Y].rowInc = 8;
        C2PlaneInfo& u = layout.planes[C2PlanarLayout::PLANE_U];
        u.colInc = abs(colours);
        u.rowInc = 8;
        layout.planes[C2PlanarLayout::PLANE_V] = u;
        uint8_t* const first = memory + 16;
        uint8_t* const other = colours == 1 ? memory + 32 : first + 1;
        uint8_t* const planes[] = {memory, colours > 0 ? first : other, colours > 0 ? other : first};
        copyPicture(nv12, 4, 2, layout, planes);
        CHECK(memcmp(memory, nv12, 4) == 0 && memcmp(memory + 8, nv12 + 4, 4) == 0 && memory[4] == 0);
        CHECK(planes[1][0] == 11 && planes[1][abs(colours)] == 12);
        CHECK(planes[2][0] == 21 && planes[2][abs(colours)] == 22);
    }
}

}  // namespace

int main() {
    theHostNamesItsFormatsOrRefuses();
    onlyTheNamedFormatsAreOffered();
    everyWorkIsAnswered();
    theEndIsSaidAfterTheLastPicture();
    aFlushTakesBackWhatIsNotAnswered();
    aFlushEndsTheWaitForABuffer();
    aStopKeepsTheConnection();
    whatCannotGoOnIsAnError();
    picturesFitEveryLayout();
    puts("luzarix-video: tests passed");
    return 0;
}
